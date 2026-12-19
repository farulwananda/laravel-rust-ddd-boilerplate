use laravel::hash::Password;

use crate::modules::auth::domain::User;

#[laravel::input]
#[validate(anyone)]
pub struct RegisterForm {
    #[validate(required, max_length(255), label = "nama")]
    pub name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email), label = "email")]
    pub email: String,
    #[validate(required, min_length(8), confirmed.message("Konfirmasi kata sandi tidak sama."), label = "kata sandi")]
    pub password: Password,
    #[validate(required, max_length(255), label = "nama perangkat")]
    pub device_name: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct LoginForm {
    #[transform(lowercase)]
    #[validate(required, email, label = "email")]
    pub email: String,
    #[validate(required, label = "kata sandi")]
    pub password: String,
    #[validate(required, max_length(255), label = "nama perangkat")]
    pub device_name: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct GoogleLoginForm {
    #[validate(required, label = "token Google")]
    pub access_token: String,
    #[validate(required, max_length(255), label = "nama perangkat")]
    pub device_name: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct ForgotPasswordForm {
    #[transform(lowercase)]
    #[validate(required, email, label = "email")]
    pub email: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct ResetPasswordForm {
    #[validate(required, label = "kode atur ulang kata sandi")]
    pub token: String,
    #[transform(lowercase)]
    #[validate(required, email, label = "email")]
    pub email: String,
    #[validate(required, min_length(8), confirmed.message("Konfirmasi kata sandi tidak sama."), label = "kata sandi")]
    pub password: Password,
}
