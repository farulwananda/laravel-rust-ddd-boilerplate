//! Every model the API shows has a lowercase ULID `public_id`; the numeric `id` stays internal.

use laravel::model::{Column, Draft};
use laravel::str::Ulid;

/// Gives a new record its public id. Call it from the model's `creating` hook.
pub fn assign<M>(draft: &mut Draft<M>, column: Column<M, Ulid>) {
    draft.set(column, laravel::str::ulid());
}
