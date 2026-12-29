//! The count of uncertain calls, as an input of the engine.

/// What became of the count of uncertain calls (#972).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Count {
    /// The session was resumed: what is counted is from an earlier sitting.
    Carried,
    /// The operator ended the count, having looked.
    Dismissed,
    /// A resume found that an uncertain gate call had filed its receipt
    /// (#456, #1541): the model is told of it with its next request.
    /// `what` names the call, its tool and subject.
    Filed {
        call: crate::id::CallId,
        what: String,
        receipt: String,
    },
}

/// How a request to the operator came to be closed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Closure {
    /// The operator answered it.
    Answered,
    /// Its agent's turn ended while it waited.
    Withdrawn,
    /// Its wait passed `ask.wait_s`.
    Expired,
    /// The session resumed.
    Resumed,
}
