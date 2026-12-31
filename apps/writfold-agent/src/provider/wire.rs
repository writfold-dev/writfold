//! Wire adapters behind the single [`writfold_harness::port::Model`] port:
//! OpenAI Responses (built into `provider`) and Chat Completions streaming
//! (`chat`, #1121), which serves Kimi Code (#1122) and Z.ai GLM (#1123).

pub mod chat;
