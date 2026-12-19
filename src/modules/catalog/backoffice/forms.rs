use laravel::str::Ulid;
use laravel::validation::Sometimes;

use crate::modules::catalog::domain::Category;

#[laravel::input]
#[validate(authenticated)]
pub struct CategoryForm {
    #[validate(required, max_length(255), label = "nama")]
    pub name: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ProductForm {
    #[validate(
        required,
        exists(Category::public_id).message(":Attribute yang dipilih tidak ditemukan."),
        label = "kategori"
    )]
    pub category_id: Ulid,
    #[validate(required, max_length(255), label = "nama")]
    pub name: String,
    #[validate(label = "deskripsi")]
    pub description: Option<String>,
    #[validate(required, min_value(1), label = "harga")]
    pub price: i64,
    #[validate(required, min_value(0), label = "stok")]
    pub stock: i64,
    #[validate(label = "status aktif")]
    pub is_active: Sometimes<bool>,
}
