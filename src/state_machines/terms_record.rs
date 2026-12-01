use super::{Expect, Labeled, Machine, Writer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermsState {
    New,
    NoRecord,
    Shown,
    Agreed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermsEvent {
    Registers,
    ReadsTerms,
    ReadsPrivacy,
    Dismisses,
    AdminClears,
}

use TermsEvent as E;
use TermsState as S;

const STORE: &str = "src/terms/actions.rs:store_record";

pub const TERMS_RECORD: Machine<TermsState, TermsEvent> = Machine {
    name: "Terms record",
    summary: "Whether an account agreed to, or was shown, the current Terms and Privacy policy; while it has neither, its pages show the update banner.",
    states: &[S::New, S::NoRecord, S::Shown, S::Agreed],
    terminal: &[],
    events: &[
        E::Registers,
        E::ReadsTerms,
        E::ReadsPrivacy,
        E::Dismisses,
        E::AdminClears,
    ],
    stored_in: &["terms_records", "terms_records.*"],
    rules: &[ONE_EVENT_PER_RECORD, BANNER_UNTIL_RECORDED],
    writers: &[
        Writer {
            caller: STORE,
            query: "query_insert_terms_record",
            events: &[E::Registers, E::ReadsTerms, E::ReadsPrivacy, E::Dismisses],
        },
        Writer {
            caller: "src/terms/actions.rs:seed_current_agreement",
            query: "query_insert_terms_record",
            events: &[],
        },
        Writer {
            caller: "src/terms/actions.rs:clear_terms",
            query: "query_delete_terms_records",
            events: &[E::AdminClears],
        },
    ],
};

pub const ONE_EVENT_PER_RECORD: &str =
    "Writing a record logs exactly one terms event; anything else logs none.";
pub const BANNER_UNTIL_RECORDED: &str = "With no other toast open, a signed-in account page shows the update banner exactly while the account has no record for the current version.";

pub fn expect(from: TermsState, event: TermsEvent) -> Expect<TermsState> {
    use Expect::{Moves, Refused};
    match (from, event) {
        (S::New, E::Registers) => Moves(S::Agreed),
        (S::NoRecord, E::ReadsTerms | E::ReadsPrivacy | E::Dismisses) => Moves(S::Shown),
        (S::Shown | S::Agreed, E::AdminClears) => Moves(S::NoRecord),
        (S::New, E::ReadsTerms | E::ReadsPrivacy | E::Dismisses | E::AdminClears)
        | (S::NoRecord, E::Registers | E::AdminClears)
        | (S::Shown | S::Agreed, E::Registers | E::ReadsTerms | E::ReadsPrivacy | E::Dismisses) => {
            Refused
        }
    }
}

impl Labeled for TermsState {
    fn id(self) -> &'static str {
        match self {
            S::New => "new",
            S::NoRecord => "no_record",
            S::Shown => "shown",
            S::Agreed => "agreed",
        }
    }

    fn label(self) -> &'static str {
        match self {
            S::New => "No account yet",
            S::NoRecord => "No record for the current version",
            S::Shown => "Shown the current version",
            S::Agreed => "Agreed to the current version",
        }
    }
}

impl Labeled for TermsEvent {
    fn id(self) -> &'static str {
        match self {
            E::Registers => "registers",
            E::ReadsTerms => "reads_terms",
            E::ReadsPrivacy => "reads_privacy",
            E::Dismisses => "dismisses",
            E::AdminClears => "admin_clears",
        }
    }

    fn label(self) -> &'static str {
        match self {
            E::Registers => "Registers with this address",
            E::ReadsTerms => "Opens the Terms page",
            E::ReadsPrivacy => "Opens the Privacy policy page",
            E::Dismisses => "Dismisses the update banner",
            E::AdminClears => "An admin runs clear-terms for the address",
        }
    }
}

#[cfg(test)]
mod tests;
