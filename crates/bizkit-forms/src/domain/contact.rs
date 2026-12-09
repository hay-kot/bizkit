//! The contact a submission carries: an email address and maybe a name.

use std::collections::BTreeMap;

use bizkit_core::contacts::MAX_NAME;

use super::fields::is_plausible_email;
use super::{FieldDef, FieldKind, FieldValue};

const EMAIL_FIELD: &str = "email";
const NAME_FIELD: &str = "name";

/// An address someone gave, with the name that came along.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Contact {
    pub email: String,
    pub name: Option<String>,
}

/// The contact in `data`. With field definitions it is the first `email`
/// field in definition order that holds a value, since validation already
/// checked those. Without definitions it is a field named `email` whose
/// value looks like an address. The name comes from a field named `name`.
pub(crate) fn find_contact(
    defs: &[FieldDef],
    data: &BTreeMap<String, FieldValue>,
) -> Option<Contact> {
    let email = if defs.is_empty() {
        first_value(data, EMAIL_FIELD).filter(|value| is_plausible_email(value))
    } else {
        defs.iter()
            .filter(|def| def.kind == FieldKind::Email)
            .find_map(|def| first_value(data, &def.name))
    }?;
    let name = first_value(data, NAME_FIELD).map(|name| name.chars().take(MAX_NAME).collect());
    Some(Contact { email, name })
}

fn first_value(data: &BTreeMap<String, FieldValue>, name: &str) -> Option<String> {
    data.get(name)?
        .values()
        .iter()
        .map(|value| value.trim())
        .find(|v| !v.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(pairs: &[(&str, &str)]) -> BTreeMap<String, FieldValue> {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), FieldValue::One((*v).to_owned()))).collect()
    }

    fn def(name: &str, kind: FieldKind) -> FieldDef {
        FieldDef {
            name: name.to_owned(),
            label: None,
            kind,
            required: false,
            max_length: None,
            options: Vec::new(),
            multiple: false,
        }
    }

    #[test]
    fn undefined_forms_use_a_plausible_email_field() {
        let found = find_contact(&[], &data(&[("email", "a@b.io"), ("name", "Ada")]));
        assert_eq!(found, Some(Contact { email: "a@b.io".into(), name: Some("Ada".into()) }));
        assert_eq!(find_contact(&[], &data(&[("email", "nope")])), None, "not an address");
        assert_eq!(find_contact(&[], &data(&[("mail", "a@b.io")])), None, "wrong field name");
    }

    #[test]
    fn defined_forms_use_the_first_email_typed_field() {
        let defs = [def("contact", FieldKind::Email), def("backup", FieldKind::Email)];
        let found = find_contact(&defs, &data(&[("backup", "z@b.io"), ("contact", "a@b.io")]));
        assert_eq!(found.map(|c| c.email), Some("a@b.io".to_owned()));
        let skipped = find_contact(&defs, &data(&[("backup", "z@b.io")]));
        assert_eq!(skipped.map(|c| c.email), Some("z@b.io".to_owned()), "first with a value");
    }

    #[test]
    fn a_field_named_email_of_another_kind_is_not_an_address() {
        let defs = [def("email", FieldKind::Text)];
        assert_eq!(find_contact(&defs, &data(&[("email", "a@b.io")])), None);
    }

    #[test]
    fn long_names_are_cut() {
        let long = "x".repeat(MAX_NAME + 50);
        let found = find_contact(&[], &data(&[("email", "a@b.io"), ("name", &long)]));
        assert_eq!(found.and_then(|c| c.name).map(|n| n.chars().count()), Some(MAX_NAME));
    }
}
