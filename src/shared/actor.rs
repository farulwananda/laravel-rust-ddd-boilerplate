//! Who is acting in the current request: the user an auth guard signed the request in as. The activity log, the
//! idempotency scope and permission and ownership checks read it.

const CONTEXT_KEY: &str = "user_id";

/// Signs the rest of the request in as `user_id`.
pub fn sign_in(user_id: u64) {
    laravel::context::add(CONTEXT_KEY, user_id);
}

/// The signed-in user's id, or `None` for a guest or a console command.
pub fn user_id() -> Option<u64> {
    laravel::context::get::<u64>(CONTEXT_KEY)
}
