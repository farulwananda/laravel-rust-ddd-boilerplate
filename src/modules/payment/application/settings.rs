use laravel::config::Section;

/// Configures the Payment module. The DOKU credentials are in [`crate::modules::payment::doku::DokuSettings`].
#[derive(Debug, Clone, Section)]
pub struct PaymentSettings {
    /// How long a new payment stays open, in minutes, never past its order's deadline.
    #[env("DOKU_PAYMENT_EXPIRY_MINUTES", default = 60)]
    pub expiry_minutes: i64,
}
