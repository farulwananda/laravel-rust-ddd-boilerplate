//! Indonesian validation messages. Laravel for Rust writes its rule messages in English with no translation hook,
//! and a rule's `.message(...)` takes only a literal, so the error renderer translates each English message here,
//! like a `lang/id/validation.php`. Give every field an Indonesian `label`, which fills `:attribute`. A message
//! with no match (an Indonesian `.message`, `invalid!` or `invalid =`) passes unchanged.

use serde_json::Value;

/// English rule messages (as Laravel for Rust words them) and their Indonesian wording.
const MESSAGES: &[(&str, &str)] = &[
    ("The :attribute field is required.", ":Attribute wajib diisi."),
    ("The :attribute field must be present.", ":Attribute wajib dikirim."),
    ("The :attribute field is prohibited.", ":Attribute tidak boleh diisi."),
    (
        "The :attribute field is required when :other is :value.",
        ":Attribute wajib diisi bila :other :value.",
    ),
    (
        "The :attribute field is prohibited when :other is :value.",
        ":Attribute tidak boleh diisi bila :other :value.",
    ),
    (
        "The :attribute field must be a valid email address.",
        ":Attribute harus berupa alamat email yang valid.",
    ),
    (
        "The :attribute field must be at least :min characters.",
        ":Attribute minimal berisi :min karakter.",
    ),
    (
        "The :attribute field must not be greater than :max characters.",
        ":Attribute tidak boleh lebih dari :max karakter.",
    ),
    (
        "The :attribute field must not be greater than :max bytes.",
        ":Attribute tidak boleh lebih dari :max byte.",
    ),
    (
        "The :attribute field must be at least :min.",
        ":Attribute minimal :min.",
    ),
    (
        "The :attribute field must not be greater than :max.",
        ":Attribute maksimal :max.",
    ),
    (
        "The :attribute field must be between :min and :max.",
        ":Attribute harus di antara :min dan :max.",
    ),
    (
        "The :attribute field must have at least :min items.",
        ":Attribute minimal berisi :min item.",
    ),
    (
        "The :attribute field must not have more than :max items.",
        ":Attribute tidak boleh lebih dari :max item.",
    ),
    (
        "The :attribute field has a duplicate value.",
        ":Attribute tidak boleh berisi data yang sama.",
    ),
    (
        "The :attribute field confirmation does not match.",
        "Konfirmasi :attribute tidak cocok.",
    ),
    ("The :attribute has already been taken.", ":Attribute sudah dipakai."),
    (
        "The selected :attribute is invalid.",
        ":Attribute yang dipilih tidak tersedia.",
    ),
    ("The :attribute field must be a valid ULID.", ":Attribute tidak valid."),
    ("The :attribute field must be a valid UUID.", ":Attribute tidak valid."),
    (
        "The :attribute field must be a valid URL.",
        ":Attribute harus berupa URL yang valid.",
    ),
    (
        "The :attribute field must be an integer.",
        ":Attribute harus berupa angka bulat.",
    ),
    (
        "The :attribute field must be a number.",
        ":Attribute harus berupa angka.",
    ),
    (
        "The :attribute field must be a finite number.",
        ":Attribute harus berupa angka.",
    ),
    (
        "The :attribute field must be true or false.",
        ":Attribute harus dipilih ya atau tidak.",
    ),
    (
        "The :attribute field must be a string.",
        ":Attribute harus berupa teks.",
    ),
    (
        "The :attribute field must be an array.",
        ":Attribute harus berupa daftar.",
    ),
    (
        "The :attribute field must be a list.",
        ":Attribute harus berupa daftar.",
    ),
    (
        "The :attribute field must be a single character.",
        ":Attribute harus berupa satu karakter.",
    ),
    (
        "The :attribute field must be a valid date.",
        ":Attribute harus berupa tanggal yang valid.",
    ),
    (
        "The :attribute field format is invalid.",
        "Format :attribute tidak valid.",
    ),
    ("The :attribute field is invalid.", ":Attribute tidak valid."),
];

/// Translates the field errors of a 422 (`{field: [messages]}`).
pub(super) fn translate(mut errors: Value) -> Value {
    if let Some(fields) = errors.as_object_mut() {
        for messages in fields.values_mut().filter_map(Value::as_array_mut) {
            for message in messages.iter_mut() {
                if let Some(text) = message.as_str() {
                    *message = Value::String(translate_message(text));
                }
            }
        }
    }

    errors
}

fn translate_message(message: &str) -> String {
    MESSAGES
        .iter()
        .find_map(|(english, indonesian)| {
            let mut values = Vec::new();
            matches(english, message, &mut values).then(|| fill(indonesian, &values))
        })
        .unwrap_or_else(|| message.to_owned())
}

/// Matches `text` against `template`, collecting each `:placeholder`'s value. A placeholder takes the shortest
/// text that lets the rest of the template match.
fn matches<'a>(template: &str, text: &'a str, values: &mut Vec<(String, &'a str)>) -> bool {
    let Some(start) = template.find(':') else {
        return template == text;
    };
    let Some(rest) = text.strip_prefix(&template[..start]) else {
        return false;
    };
    let after = &template[start + 1..];
    let end = after
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .unwrap_or(after.len());
    let (name, template_rest) = (after[..end].to_lowercase(), &after[end..]);

    for split in (1..=rest.len()).filter(|i| rest.is_char_boundary(*i)) {
        let mark = values.len();
        values.push((name.clone(), &rest[..split]));
        if matches(template_rest, &rest[split..], values) {
            return true;
        }
        values.truncate(mark);
    }

    false
}

fn fill(template: &str, values: &[(String, &str)]) -> String {
    let mut text = template.to_owned();
    for (name, value) in values {
        text = text.replace(&format!(":{}", capitalize(name)), &capitalize(value));
        text = text.replace(&format!(":{name}"), value);
    }

    text
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str()
    })
}

#[cfg(test)]
mod tests {
    use super::translate_message;

    #[test]
    fn english_rule_messages_become_indonesian() {
        assert_eq!(translate_message("The email field is required."), "Email wajib diisi.");
        assert_eq!(
            translate_message("The kata sandi field must be at least 8 characters."),
            "Kata sandi minimal berisi 8 karakter."
        );
        assert_eq!(
            translate_message("The selected peran is invalid."),
            "Peran yang dipilih tidak tersedia."
        );
        assert_eq!(translate_message("Stok kopi tinggal 2."), "Stok kopi tinggal 2.");
    }
}
