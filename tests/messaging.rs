use app::modules::auth::domain::User;
use app::modules::order::application::OrderPaidMail;
use app::modules::order::domain::{Order, OrderStatus};
use app::modules::order::{ExpiredLine, OrderExpired, OrderPaid};
use app::modules::payment::PaymentSucceeded;
use app::modules::payment::application;
use app::modules::payment::domain::Payment;
use app::shared::messaging::{Message, RelayMessages};
use laravel::db::{self, col, values};
use laravel::mail;
use laravel::model::create;
use laravel::queue;
use laravel::str::Ulid;
use laravel::testing::prelude::*;
use serde_json::Value;

async fn pending_payment() -> Payment {
    let user = User::factory().create().await.unwrap();
    let order = create!(Order::factory().for_customer(user.id, user.public_id) { total_amount: 150_000i64 })
        .await
        .unwrap();

    Payment::factory()
        .for_order(
            order.id,
            order.public_id,
            order.user_id,
            order.user_public_id,
            order.total_amount,
        )
        .create()
        .await
        .unwrap()
}

async fn settle(payment: &Payment) {
    application::settle(&payment.reference, payment.amount)
        .await
        .unwrap()
        .expect("a settled payment");
}

async fn status_of(payment: &Payment) -> OrderStatus {
    Order::find(payment.order_id).await.unwrap().unwrap().status
}

#[derive(db::FromRow)]
struct Recorded {
    name: String,
    #[db(json)]
    payload: Value,
}

#[laravel::test]
async fn module_messages_are_versioned_json_with_public_ids(_app: Application) {
    let _mail = mail::fake();
    let payment = pending_payment().await;

    settle(&payment).await;

    let recorded: Vec<Recorded> = db::table("outbox_messages")
        .select(["name", "payload"])
        .order_by("id")
        .get()
        .await
        .unwrap();
    let recorded: Vec<_> = recorded.into_iter().map(|row| (row.name, row.payload)).collect();
    assert_eq!(
        recorded,
        [
            (
                "payment.succeeded.v1".to_owned(),
                json!({ "order_id": payment.order_public_id.to_string(), "payment_id": payment.public_id.to_string() }),
            ),
            (
                "order.paid.v1".to_owned(),
                json!({ "order_id": payment.order_public_id.to_string() }),
            ),
        ]
    );
    let unrelayed = db::table("outbox_messages")
        .filter(col("relayed_at").is_null())
        .count()
        .await
        .unwrap();
    assert_eq!(unrelayed, 0);
}

fn reads_back<M: Message + PartialEq + std::fmt::Debug>(message: M, payload: Value) {
    let json = serde_json::to_string(&message).unwrap();

    assert_eq!(serde_json::from_str::<Value>(&json).unwrap(), payload, "{}", M::NAME);
    assert_eq!(serde_json::from_str::<M>(&json).unwrap(), message, "{}", M::NAME);
}

#[test]
fn each_message_reads_back_from_its_own_payload() {
    let order: Ulid = "01jfx3k9q2m8zb7t4r6wn5yh0c".parse().unwrap();
    let payment: Ulid = "01jfx3k9q2m8zb7t4r6wn5yh0d".parse().unwrap();
    let product: Ulid = "01jfx3k9q2m8zb7t4r6wn5yh0e".parse().unwrap();

    reads_back(
        PaymentSucceeded {
            order_id: order,
            payment_id: payment,
        },
        json!({ "order_id": "01jfx3k9q2m8zb7t4r6wn5yh0c", "payment_id": "01jfx3k9q2m8zb7t4r6wn5yh0d" }),
    );
    reads_back(
        OrderPaid { order_id: order },
        json!({ "order_id": "01jfx3k9q2m8zb7t4r6wn5yh0c" }),
    );
    reads_back(
        OrderExpired {
            order_id: order,
            lines: vec![ExpiredLine {
                product_id: product,
                quantity: 2,
            }],
        },
        json!({
            "order_id": "01jfx3k9q2m8zb7t4r6wn5yh0c",
            "lines": [{ "product_id": "01jfx3k9q2m8zb7t4r6wn5yh0e", "quantity": 2 }],
        }),
    );
}

#[laravel::test]
async fn a_message_is_handled_once_even_when_it_is_relayed_again(app: Application) {
    let mail = mail::fake();
    let payment = pending_payment().await;
    settle(&payment).await;

    db::table("outbox_messages")
        .filter(col("id").gt(0))
        .update(values! { relayed_at: None::<laravel::time::Timestamp> })
        .await
        .unwrap();
    app.command("messages:relay")
        .await
        .assert_successful()
        .assert_error_output_contains("Relayed 2 message(s).");

    mail.assert_sent_times::<OrderPaidMail>(1);
    app.assert_database_count("processed_messages", 2).await;
}

#[laravel::test]
async fn the_next_relay_delivers_a_message_the_commit_did_not_hand_over(app: Application) {
    let mail = mail::fake();
    let _queue = queue::fake().only::<RelayMessages>();
    let payment = pending_payment().await;

    settle(&payment).await;
    assert_eq!(status_of(&payment).await, OrderStatus::Pending);

    app.command("messages:relay").await.assert_successful();
    // The order's own message was recorded by the delivery, after the faked relay: the next run sends it...
    app.command("messages:relay").await.assert_successful();

    assert_eq!(status_of(&payment).await, OrderStatus::Paid);
    mail.assert_sent_times::<OrderPaidMail>(1);
}

#[laravel::test]
async fn a_message_must_be_recorded_inside_a_transaction(_app: Application) {
    let outside = app::shared::messaging::record(&OrderPaid {
        order_id: laravel::str::ulid(),
    })
    .await;

    assert!(outside.is_err(), "recording outside a transaction should fail");
}
