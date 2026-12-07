// SPDX-License-Identifier: GPL-3.0-only

//! The OSC 1337 `SetUserVar` grammar, the consumer's side of the fork's
//! rule: the fork splits the sequence's OSC framing and the slices cross
//! verbatim, so the name's charset, the caps and the UTF-8 check are
//! decided here. A program in a pane declares a variable with
//! `ESC ] 1337 ; SetUserVar = name = base64 BEL`, and a well-formed report
//! forwards to the bus as `user-var-changed`.

#![warn(clippy::indexing_slicing, clippy::arithmetic_side_effects)]

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

/// The longest name a report may declare.
const NAME_MAX_LEN: usize = 64;

/// The longest value a report may decode to: the output channel's line cap.
const VALUE_MAX_LEN: usize = 4096;

/// The longest base64 body that can decode within [`VALUE_MAX_LEN`]: four
/// characters per three bytes, padded.
const ENCODED_MAX_LEN: usize = VALUE_MAX_LEN.div_ceil(3) * 4;

/// The OSC 1337 key every report starts with. The match is exact and
/// case-sensitive.
const PREFIX: &[u8] = b"SetUserVar=";

/// What one OSC 1337 body is to the user-var grammar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    /// A well-formed report: the declared name and the decoded value, the
    /// empty string included.
    Var { name: String, value: String },
    /// A report that broke a rule. It forwards nothing and costs one line.
    Refused(Refusal),
    /// A body of another grammar, the image opcodes', which stays with the
    /// engine's image note.
    NotAVar,
}

/// The rule a refused report broke, as the refusal line states it. No
/// variant carries report bytes: a program must not put its own text on
/// the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The body split into more than one slice.
    ExtraSlice,
    /// No `=` separates the name from the value.
    NoSeparator,
    /// The name is empty or over 64 bytes.
    NameLen,
    /// The name has a byte outside ASCII letters, digits, `_`, `-` and `.`.
    NameCharset,
    /// The value is over 4,096 bytes.
    ValueLen,
    /// The value is not standard base64.
    Base64,
    /// The value does not decode to UTF-8.
    Utf8,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let line = match self {
            Self::ExtraSlice => "the report carries more than one semicolon slice",
            Self::NoSeparator => "no = separates the name from the value",
            Self::NameLen => "the name is not 1 to 64 bytes",
            Self::NameCharset => {
                "the name has a byte outside ASCII letters, digits, `_`, `-` and `.`"
            }
            Self::ValueLen => "the value is over 4096 bytes",
            Self::Base64 => "the value is not standard base64",
            Self::Utf8 => "the value does not decode to UTF-8",
        };
        f.write_str(line)
    }
}

/// Parse the fork's slices of one OSC 1337 body under the `SetUserVar`
/// grammar. The caps are checked before anything is decoded or copied, so
/// no allocation grows with a report that stands to be refused.
///
/// # Examples
///
/// ```
/// use dropterm::core::terminal::user_var::{self, Parsed};
///
/// let report = vec![b"SetUserVar=NOTE=dmFsdWU=".to_vec()];
/// assert_eq!(
///     user_var::parse(&report),
///     Parsed::Var {
///         name: "NOTE".to_owned(),
///         value: "value".to_owned(),
///     }
/// );
/// ```
pub fn parse(params: &[Vec<u8>]) -> Parsed {
    let Some(first) = params.first() else {
        return Parsed::NotAVar;
    };
    let Some(rest) = first.strip_prefix(PREFIX) else {
        return Parsed::NotAVar;
    };
    // Neither a name nor a base64 body can hold a `;`, so a second slice
    // can only be a malformed report.
    if params.len() > 1 {
        return Parsed::Refused(Refusal::ExtraSlice);
    }
    match name_value(rest) {
        Ok((name, value)) => Parsed::Var { name, value },
        Err(refusal) => Parsed::Refused(refusal),
    }
}

/// The name and the value of one `SetUserVar=` report, or the rule it
/// broke.
fn name_value(rest: &[u8]) -> Result<(String, String), Refusal> {
    let mut split = rest.splitn(2, |&byte| byte == b'=');
    let name = split.next().unwrap_or_default();
    let encoded = split.next().ok_or(Refusal::NoSeparator)?;
    let name = parse_name(name)?;
    // The bound on the base64 body comes first: the decoder sizes its
    // output from the body's length.
    if encoded.len() > ENCODED_MAX_LEN {
        return Err(Refusal::ValueLen);
    }
    let decoded = STANDARD.decode(encoded).map_err(|_| Refusal::Base64)?;
    if decoded.len() > VALUE_MAX_LEN {
        return Err(Refusal::ValueLen);
    }
    let value = String::from_utf8(decoded).map_err(|_| Refusal::Utf8)?;
    Ok((name.to_owned(), value))
}

/// The declared name as text, or the rule its bytes broke.
fn parse_name(name: &[u8]) -> Result<&str, Refusal> {
    if name.is_empty() || name.len() > NAME_MAX_LEN {
        return Err(Refusal::NameLen);
    }
    match std::str::from_utf8(name) {
        Ok(name)
            if name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_-.".contains(&byte)) =>
        {
            Ok(name)
        }
        _ => Err(Refusal::NameCharset),
    }
}

#[cfg(test)]
mod tests {
    use super::{ENCODED_MAX_LEN, Parsed, Refusal, parse};
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;

    /// The fork's slices for one OSC 1337 body: one sequence, one slice.
    fn slices(body: &[u8]) -> Vec<Vec<u8>> {
        vec![body.to_vec()]
    }

    /// Parse `SetUserVar=<name>=<the base64 of value>`.
    fn report(name: &str, value: &[u8]) -> Parsed {
        let mut body = format!("SetUserVar={name}=").into_bytes();
        body.extend_from_slice(STANDARD.encode(value).as_bytes());
        parse(&slices(&body))
    }

    fn var(name: &str, value: &str) -> Parsed {
        Parsed::Var {
            name: name.to_owned(),
            value: value.to_owned(),
        }
    }

    #[test]
    fn a_lower_case_prefix_is_not_a_var() {
        let body = slices(b"setuservar=NOTE=dmFsdWU=");
        assert_eq!(parse(&body), Parsed::NotAVar);
    }

    #[test]
    fn a_file_body_is_not_a_var() {
        let body = vec![b"File=inline=1".to_vec(), b"width=4".to_vec()];
        assert_eq!(parse(&body), Parsed::NotAVar);
    }

    #[test]
    fn no_slices_are_not_a_var() {
        assert_eq!(parse(&[]), Parsed::NotAVar);
    }

    #[test]
    fn the_first_equals_after_the_prefix_splits_name_from_value() {
        // `dmFsdWU=` is `value`: the padding `=` stays with the value.
        assert_eq!(report("NOTE", b"value"), var("NOTE", "value"));
    }

    #[test]
    fn both_padding_equals_stay_in_the_value() {
        assert_eq!(report("NOTE", b"a"), var("NOTE", "a"));
    }

    #[test]
    fn a_body_with_no_separator_refuses() {
        let body = slices(b"SetUserVar=NOTE");
        assert_eq!(parse(&body), Parsed::Refused(Refusal::NoSeparator));
    }

    #[test]
    fn a_body_of_two_slices_refuses() {
        let body = vec![b"SetUserVar=NOTE=aGk=".to_vec(), b"extra".to_vec()];
        assert_eq!(parse(&body), Parsed::Refused(Refusal::ExtraSlice));
    }

    #[test]
    fn an_empty_name_refuses() {
        assert_eq!(report("", b"value"), Parsed::Refused(Refusal::NameLen));
    }

    #[test]
    fn a_one_byte_name_passes() {
        assert_eq!(report("N", b""), var("N", ""));
    }

    #[test]
    fn a_sixty_four_byte_name_passes() {
        let name = "N".repeat(64);
        assert_eq!(report(&name, b""), var(&name, ""));
    }

    #[test]
    fn a_sixty_five_byte_name_refuses() {
        assert_eq!(
            report(&"N".repeat(65), b""),
            Parsed::Refused(Refusal::NameLen)
        );
    }

    #[test]
    fn a_name_with_a_space_refuses() {
        assert_eq!(report("NO TE", b""), Parsed::Refused(Refusal::NameCharset));
    }

    #[test]
    fn a_name_with_a_plus_refuses() {
        assert_eq!(report("NO+TE", b""), Parsed::Refused(Refusal::NameCharset));
    }

    #[test]
    fn a_name_with_a_non_ascii_byte_refuses() {
        let mut body = b"SetUserVar=NOT".to_vec();
        body.push(0xFF);
        body.extend_from_slice(b"=");
        assert_eq!(parse(&slices(&body)), Parsed::Refused(Refusal::NameCharset));
    }

    #[test]
    fn a_name_may_use_digits_underscore_dash_and_dot() {
        assert_eq!(report("a-Z_0.9", b""), var("a-Z_0.9", ""));
    }

    #[test]
    fn an_empty_body_is_the_empty_string() {
        let body = slices(b"SetUserVar=NOTE=");
        assert_eq!(parse(&body), var("NOTE", ""));
    }

    #[test]
    fn bad_base64_refuses() {
        let body = slices(b"SetUserVar=NOTE=not*base64");
        assert_eq!(parse(&body), Parsed::Refused(Refusal::Base64));
    }

    #[test]
    fn an_unpadded_value_refuses() {
        // `value` without its padding: standard base64 is padded.
        let body = slices(b"SetUserVar=NOTE=dmFsdWU");
        assert_eq!(parse(&body), Parsed::Refused(Refusal::Base64));
    }

    #[test]
    fn a_value_that_is_not_utf8_refuses() {
        assert_eq!(report("NOTE", &[0xFF]), Parsed::Refused(Refusal::Utf8));
    }

    #[test]
    fn a_4096_byte_value_passes() {
        let value = "x".repeat(4096);
        assert_eq!(report("NOTE", &[b'x'; 4096]), var("NOTE", &value));
    }

    #[test]
    fn a_4097_byte_value_refuses() {
        assert_eq!(
            report("NOTE", &[b'x'; 4097]),
            Parsed::Refused(Refusal::ValueLen)
        );
    }

    #[test]
    fn the_encoded_cap_is_what_a_4096_byte_value_encodes_to() {
        assert_eq!(STANDARD.encode([0u8; 4096]).len(), ENCODED_MAX_LEN);
    }

    #[test]
    fn an_over_long_body_is_bounded_before_it_decodes() {
        // `@` is not base64, so a decode would refuse with `Base64`. The
        // length answers first instead.
        let mut body = b"SetUserVar=NOTE=".to_vec();
        body.extend(std::iter::repeat_n(b'@', ENCODED_MAX_LEN.saturating_add(1)));
        assert_eq!(parse(&slices(&body)), Parsed::Refused(Refusal::ValueLen));
    }

    #[test]
    fn a_body_at_the_encoded_cap_still_decodes() {
        // One under the bound, the same `@`s reach the decoder.
        let mut body = b"SetUserVar=NOTE=".to_vec();
        body.extend(std::iter::repeat_n(b'@', ENCODED_MAX_LEN));
        assert_eq!(parse(&slices(&body)), Parsed::Refused(Refusal::Base64));
    }
}
