use laravel::config::Section;

/// Configures the Order module.
#[derive(Debug, Clone, Section)]
pub struct OrderSettings {
    /// How long a customer has to pay a new order, in minutes (at least 5).
    #[env("ORDER_PAYMENT_WINDOW_MINUTES", default = 60)]
    pub payment_window_minutes: i64,
    /// The extra wait after an order's deadline before `orders:expire` releases its stock, for late payment
    /// notifications, in minutes.
    #[env("ORDER_EXPIRY_GRACE_MINUTES", default = 5)]
    pub expiry_grace_minutes: i64,
}

impl OrderSettings {
    pub fn payment_window_minutes(&self) -> i64 {
        self.payment_window_minutes.max(5)
    }
}
