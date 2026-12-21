//! Messages between modules, through an outbox. A module records a message inside the transaction that makes the
//! change, so the change and the message commit together; after the commit the relay hands it to each subscribed
//! handler on the queue. No transaction spans two modules: each handler changes its own module in its own
//! transaction.
//!
//! The tables are the same in every language (`outbox_messages`, `processed_messages`), so a module moved to its own
//! service reads `outbox_messages` in `id` order and records what it handled in `processed_messages` under its own
//! consumer name.

use std::future::Future;
use std::pin::Pin;

use laravel::container::Inject;
use laravel::db::{self, col, values};
use laravel::queue::{Queueable, job};
use laravel::str::Ulid;
use laravel::time::Span;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// A fact one module tells the others, sent as JSON so a module in another language can read it too. Its fields
/// hold only JSON values and public ids, never models. A change that breaks readers gets a new name
/// (`order.paid.v2`), not a new shape.
pub trait Message: Serialize + DeserializeOwned + Send + 'static {
    /// The name on the wire, with its version, such as `order.paid.v1`.
    const NAME: &'static str;
}

type Handle = Box<dyn Fn(Value) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send>> + Send + Sync>;

struct Subscription {
    message: &'static str,
    consumer: &'static str,
    handle: Handle,
}

/// Which handlers hear which message. Each module subscribes its handlers in `application::subscribe`; `src/app.rs`
/// registers the result in the container.
#[derive(Default)]
pub struct Subscriptions(Vec<Subscription>);

impl Subscriptions {
    /// Runs `handler` for every `M`, at least once: a retry after a failure runs it again and a repeat after success
    /// is skipped. `consumer` names the handler in `processed_messages`, so keep it once messages are in flight.
    pub fn on<M, F, Fut>(&mut self, consumer: &'static str, handler: F) -> &mut Self
    where
        M: Message,
        F: Fn(M) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<()>> + Send + 'static,
    {
        self.0.push(Subscription {
            message: M::NAME,
            consumer,
            handle: Box::new(move |payload| {
                let handled = serde_json::from_value::<M>(payload).map(&handler);
                Box::pin(async move { handled?.await })
            }),
        });

        self
    }

    fn consumers_of<'a>(&'a self, message: &'a str) -> impl Iterator<Item = &'static str> + 'a {
        self.0
            .iter()
            .filter(move |subscription| subscription.message == message)
            .map(|subscription| subscription.consumer)
    }

    fn handler(&self, message: &str, consumer: &str) -> Option<&Handle> {
        self.0
            .iter()
            .find(|subscription| subscription.message == message && subscription.consumer == consumer)
            .map(|subscription| &subscription.handle)
    }
}

/// Records `message` in the outbox. Fails outside a transaction: the message would not commit with the change it
/// reports.
pub async fn record<M: Message>(message: &M) -> laravel::Result<()> {
    if !db::in_transaction()? {
        return Err(laravel::Error::msg(format!(
            "record {} inside the transaction that makes the change",
            M::NAME
        )));
    }

    db::table("outbox_messages")
        .insert(values! {
            message_id: laravel::str::ulid(),
            name: M::NAME,
            payload: db::Json(serde_json::to_value(message)?),
            occurred_at: laravel::now().timestamp(),
        })
        .await?;
    RelayMessages.dispatch().await?;

    Ok(())
}

#[derive(db::FromRow)]
struct Unrelayed {
    id: u64,
    message_id: Ulid,
    name: String,
}

const RELAY_CHUNK: u64 = 100;

/// Hands each message not yet relayed to its handlers' queue, and returns how many messages it relayed. A message
/// relayed twice is harmless: each handler skips a message it already processed.
pub async fn relay() -> laravel::Result<u64> {
    let subscriptions = laravel::resolve::<Subscriptions>().await?;
    let mut after = 0;
    let mut relayed = 0;
    loop {
        let messages: Vec<Unrelayed> = db::table("outbox_messages")
            .select(["id", "message_id", "name"])
            .filter(col("relayed_at").is_null() & col("id").gt(after))
            .order_by("id")
            .limit(RELAY_CHUNK)
            .get()
            .await?;

        for message in &messages {
            for consumer in subscriptions.consumers_of(&message.name) {
                DeliverMessage {
                    consumer: consumer.to_owned(),
                    message_id: message.message_id,
                }
                .dispatch()
                .await?;
            }
            db::table("outbox_messages")
                .filter(col("id").eq(message.id))
                .update(values! { relayed_at: laravel::now().timestamp() })
                .await?;
            after = message.id;
            relayed += 1;
        }
        if (messages.len() as u64) < RELAY_CHUNK {
            return Ok(relayed);
        }
    }
}

/// Deletes relayed messages and processed-message records older than `keep`.
pub async fn prune(keep: Span) -> laravel::Result<u64> {
    let cutoff = (laravel::now() - keep).timestamp();

    let outbox = db::table("outbox_messages")
        .filter(col("relayed_at").le(cutoff))
        .delete()
        .await?;
    let processed = db::table("processed_messages")
        .filter(col("processed_at").le(cutoff))
        .delete()
        .await?;

    Ok(outbox + processed)
}

/// Runs after every commit that records a message; `messages:relay` runs every minute for any this one missed.
#[derive(Queueable)]
pub struct RelayMessages;

#[job(name = "messages.relay")]
impl RelayMessages {
    async fn handle(self) -> laravel::Result<()> {
        relay().await?;

        Ok(())
    }
}

#[derive(db::FromRow)]
struct Stored {
    name: String,
    #[db(json)]
    payload: Value,
}

/// One handler's delivery of one message: recorded as processed in the same transaction as the handler's changes,
/// so it runs to the end once, and a failure is retried.
#[derive(Queueable)]
pub struct DeliverMessage {
    pub consumer: String,
    pub message_id: Ulid,
}

#[job(name = "messages.deliver", tries = 5, backoff = [10.seconds(), 1.minutes(), 5.minutes(), 15.minutes()])]
impl DeliverMessage {
    async fn handle(self, subscriptions: Inject<Subscriptions>) -> laravel::Result<()> {
        let stored: Stored = db::table("outbox_messages")
            .select(["name", "payload"])
            .filter(col("message_id").eq(self.message_id))
            .first_or_fail()
            .await?;
        let Some(handle) = subscriptions.handler(&stored.name, &self.consumer) else {
            return Err(laravel::Error::msg(format!(
                "{} does not subscribe to {}",
                self.consumer, stored.name
            )));
        };

        db::transaction(async |_| {
            let first = db::table("processed_messages")
                .insert_or_ignore(values! {
                    consumer: self.consumer.as_str(),
                    message_id: self.message_id,
                    processed_at: laravel::now().timestamp(),
                })
                .await?
                == 1;
            if first {
                handle(stored.payload.clone()).await?;
            }

            Ok(())
        })
        .await
    }
}
