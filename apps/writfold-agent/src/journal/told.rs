//! The `instructions` line of the journal (#846), written and read back.
use super::decode::{number, text};
use serde_json::{Value, json};
use writfold_harness::instructions::{File, Told};

/// The instruction files a session was given (#846): never their text.
pub fn encode(told: &Told) -> Value {
    let files: Vec<Value> = (told.files.iter())
        .map(|f| json!({"name": f.name, "yours": f.yours, "bytes": f.bytes, "digest": f.digest}))
        .collect();
    json!({"files": files, "skipped": told.skipped})
}

pub fn decode(v: &Value) -> Result<Told, String> {
    let files = v["files"].as_array().ok_or("instructions: no files")?;
    let skipped = v["skipped"].as_array().ok_or("instructions: no skipped")?;
    Ok(Told {
        files: (files.iter())
            .map(|file| {
                Ok(File {
                    name: text(file, "name")?,
                    yours: file["yours"].as_bool().ok_or("instructions: no yours")?,
                    bytes: number(file, "bytes")?,
                    digest: text(file, "digest")?,
                })
            })
            .collect::<Result<_, String>>()?,
        skipped: (skipped.iter())
            .map(|row| match (row[0].as_str(), row[1].as_str()) {
                (Some(name), Some(why)) => Ok((name.to_owned(), why.to_owned())),
                _ => Err("instructions: a skipped file is not two strings".to_owned()),
            })
            .collect::<Result<_, String>>()?,
    })
}
