use laravel::mail::Mailable;
use serde::{Deserialize, Serialize};

/// Sends a password reset link that opens the frontend's reset page.
#[derive(Mailable, Serialize, Deserialize)]
#[mail(subject = "Atur ulang kata sandi kamu", view = "mail.reset-password")]
pub struct ResetPasswordMail {
    pub name: String,
    pub url: String,
}
