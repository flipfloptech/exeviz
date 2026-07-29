//! The §8.3 exit-code table, as a type.
//!
//! Every way this program can fail is one of four kinds, and each kind has one
//! exit code. The mapping lives in [`CliError::exit_code`] and nowhere else —
//! §11.10 pins it with an integration test for the process-reachable rows and
//! a unit test on this function for row 4, which by definition no canned
//! invocation can reach in a correct build.
//!
//! | Code | Kind | Meaning (§8.3) |
//! |---|---|---|
//! | 0 | — | success; warnings are data and never change it (§3.7) |
//! | 2 | [`CliError::Usage`] | bad flags, unknown plate, mutually exclusive options |
//! | 3 | [`CliError::Input`] | unreadable file, empty file, not ELF/PE, incompatible sidecar |
//! | 4 | [`CliError::Internal`] | invariant panic — always a bug (§9.6) |
//! | 5 | [`CliError::Output`] | cannot write PNG/JSON, canvas allocation failure |
//!
//! Clap's own conventions have shifted across major versions, so its errors
//! are remapped onto this table by [`crate::cli::parse`] rather than being left
//! to `Error::exit`.

use std::fmt;

/// Success (§8.3 row 0).
pub(crate) const EXIT_SUCCESS: u8 = 0;
/// Usage error (§8.3 row 2).
pub(crate) const EXIT_USAGE: u8 = 2;
/// Input error (§8.3 row 3).
pub(crate) const EXIT_INPUT: u8 = 3;
/// Internal analysis failure (§8.3 row 4).
pub(crate) const EXIT_INTERNAL: u8 = 4;
/// Output error (§8.3 row 5).
pub(crate) const EXIT_OUTPUT: u8 = 5;

/// A failed run, carrying the §8.3 row it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CliError {
    /// The invocation itself is wrong (§8.3 row 2).
    Usage(String),
    /// The input cannot be read or is not something exeviz analyzes (row 3).
    Input(String),
    /// An invariant was violated — a bug in exeviz, never a property of the
    /// input (row 4, §9.6). Reached by catching the panic `finalize()`'s
    /// verification raises, so that the process reports 4 rather than the
    /// runtime's own abort code.
    Internal(String),
    /// Output could not be written (row 5).
    Output(String),
}

impl CliError {
    /// The one place §8.3's table is encoded.
    pub(crate) fn exit_code(&self) -> u8 {
        match self {
            CliError::Usage(_) => EXIT_USAGE,
            CliError::Input(_) => EXIT_INPUT,
            CliError::Internal(_) => EXIT_INTERNAL,
            CliError::Output(_) => EXIT_OUTPUT,
        }
    }

    /// Report to stderr. Nothing but the payload ever goes to stdout (§8.3).
    ///
    /// The internal case prints **one line and no detail**, deliberately. It
    /// is only ever constructed from a caught panic, so by the time this runs
    /// the panic hook has already printed the invariant that failed, its
    /// location, and `finalize()`'s own request for a bug report; repeating
    /// the message here — and the request a second time — made the same
    /// sentence appear three times in the output of a single failure.
    pub(crate) fn report(&self) {
        match self {
            CliError::Internal(_) => {
                eprintln!("exeviz: internal analysis failure (exit 4); the panic above is the bug");
            }
            other => eprintln!("exeviz: {other}"),
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CliError::Usage(message) => write!(f, "{message}"),
            CliError::Input(message) => write!(f, "{message}"),
            CliError::Internal(message) => write!(f, "{message}"),
            CliError::Output(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for CliError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// §11.10's row-4 test. Row 4 means "unreachable by any canned invocation
    /// in a correct build", so it is pinned on the mapping instead of on a
    /// process — and no test-only panic backdoor is compiled into the shipping
    /// binary to make it otherwise.
    #[test]
    fn the_invariant_panic_variant_maps_to_exit_4() {
        let error = CliError::Internal("finalize() verification failed".to_owned());
        assert_eq!(error.exit_code(), 4);
        assert_eq!(error.exit_code(), EXIT_INTERNAL);
    }

    /// The rest of the table, so a reshuffle cannot pass by leaving row 4 alone.
    #[test]
    fn every_row_of_the_table_is_pinned() {
        assert_eq!(EXIT_SUCCESS, 0);
        assert_eq!(CliError::Usage(String::new()).exit_code(), 2);
        assert_eq!(CliError::Input(String::new()).exit_code(), 3);
        assert_eq!(CliError::Internal(String::new()).exit_code(), 4);
        assert_eq!(CliError::Output(String::new()).exit_code(), 5);
    }

    /// The internal variant keeps its payload for `Display` and for tests, but
    /// [`CliError::report`] deliberately does not print it: the panic hook
    /// already did, and §9.6's bug-report request belongs in the output once.
    #[test]
    fn the_internal_variant_keeps_its_message_without_reprinting_it() {
        let error = CliError::Internal("boom".to_owned());
        assert!(matches!(error, CliError::Internal(_)));
        assert_eq!(error.to_string(), "boom");
    }
}
