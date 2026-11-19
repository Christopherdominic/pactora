//! # AI trade assistant foundation (no LLM yet)
//!
//! The assistant is designed so that a language model can *propose* actions
//! but can never *execute* anything with funds:
//!
//! ```text
//!  user / LLM ──▶ AssistantAction (typed, closed set)
//!                      │
//!                      ▼
//!              authorization::authorize()   ◀── role + trade-status rules
//!                      │
//!                      ▼
//!              executor::execute()          ◀── read-only DB access
//!                      │
//!                      ▼
//!              ActionOutcome (draft / info / unsigned intent)
//!                      │
//!                      ▼
//!   user reviews ──▶ user's wallet signs ──▶ Soroban escrow enforces rules
//! ```
//!
//! Guarantees enforced by construction in this module:
//! * Only the four actions in [`actions::AssistantAction`] exist. There is no
//!   "free-form" tool and no way to name an arbitrary contract function.
//! * Nothing here mutates the database or submits a transaction.
//! * No key material is reachable from this module (`AppState` holds none).
//! * Payment outcomes are *intents* flagged `requires_user_signature: true`.
//!
//! Plugging in an LLM later means writing an adapter that turns model tool
//! calls into `AssistantAction` JSON. The model never sees more than that.

pub mod actions;
pub mod authorization;
pub mod executor;
