use super::harness::{Kb, Result, asset};
use serde_json::{Value, json};

const SCALARS: &str = r#"required = ["zero", "enabled"]
[field.zero]
type = "integer"
enum = [-1, 0, 1]
[field.enabled]
type = "boolean"
[field.9_A-b]
type = "string"
[field.empty]
type = "string"
[field.low]
type = "integer"
[field.high]
type = "integer"
[field.digits]
type = "string""#;

#[test]
fn one_argument_is_one_scalar_and_extras_are_appended_in_byte_order() -> Result {
    let text = "  ☃,\t\"owner\":\"other\", a=b:c\\d  ";
    let special = format!("9_A-b:string={text}");
    let mut fields = [
        special.as_str(),
        "zero:integer=0",
        "enabled:boolean=false",
        "empty:string=",
        "low:integer=-9223372036854775808",
        "high:integer=9223372036854775807",
        "digits:string=15",
    ];
    let mut outputs = Vec::new();
    for case in ["forward", "reverse"] {
        let kb = Kb::new(case)?;
        kb.kind("scalar", SCALARS)?;
        let mut args = asset("scalar", &[]);
        for field in fields {
            args.extend(["--field", field]);
        }
        kb.run(&args, 0)?;
        let bytes = kb.read("sample")?;
        let row: Value = serde_json::from_str(&bytes)?;
        assert_eq!(
            row,
            json!({
                "id": "sample", "kind": "scalar", "name": "Sample", "lifecycle": "active",
                "schema_version": 1, "9_A-b": text, "digits": "15", "empty": "", "enabled": false,
                "high": i64::MAX, "low": i64::MIN, "zero": 0
            })
        );
        let keys: Vec<_> = bytes
            .lines()
            .filter_map(|l| {
                l.trim_start()
                    .strip_prefix('"')?
                    .split_once('"')
                    .map(|(k, _)| k)
            })
            .collect();
        assert_eq!(
            keys,
            [
                "id",
                "kind",
                "name",
                "lifecycle",
                "schema_version",
                "9_A-b",
                "digits",
                "empty",
                "enabled",
                "high",
                "low",
                "zero"
            ]
        );
        outputs.push(bytes);
        fields.reverse();
    }
    assert_eq!(outputs.first(), outputs.last());
    Ok(())
}

#[test]
fn malformed_fields_are_usage_errors_even_after_a_valid_occurrence() -> Result {
    let kb = Kb::new("syntax")?;
    kb.kind("scalar", SCALARS)?;
    for bad in [
        "",
        "empty",
        "empty=",
        "empty:string",
        ":string=x",
        "empty:=x",
        "empty:string:x=y",
        "empty:String=x",
        "empty:json={}",
        "empty:list=[]",
        "empty:null=null",
        "empty:file=@x",
        " empty:string=x",
        "empty :string=x",
        "empty: string=x",
        "empty.x:string=x",
        "é:string=x",
        "\"empty\":string=x",
        "em\\pty:string=x",
        "empty:string=x\r",
        "empty:string=x\ny:string=z",
        "enabled:boolean=",
        "enabled:boolean=True",
        "enabled:boolean=0",
        "enabled:boolean=false ",
        "zero:integer=",
        "zero:integer=-0",
        "zero:integer=01",
        "zero:integer=+1",
        "zero:integer= 1",
        "zero:integer=\"1\"",
        "zero:integer=1.0",
        "zero:integer=1e0",
        "zero:integer=1_0",
        "zero:integer=9223372036854775808",
        "zero:integer=-9223372036854775809",
    ] {
        kb.reject(
            &asset("scalar", &["--field", "digits:string=ok", "--field", bad]),
            1,
            &[],
        )?;
    }
    kb.reject(&asset("scalar", &["--field"]), 1, &["--field"])?;
    Ok(())
}

#[test]
fn raw_kind_is_one_qualified_name_not_csv() -> Result {
    let kb = Kb::new("kind-grammar")?;
    kb.kind("db", "[field.n]\ntype = \"integer\"")?;
    for kind in ["db,", ",db", "db,,", "db,db", "db/", "/db", "org//db"] {
        kb.reject(&asset(kind, &["--field=n:integer=1"]), 1, &[])?;
    }
    Ok(())
}

#[test]
fn field_is_owned_only_by_record_asset_even_before_the_positional_kind() -> Result {
    let kb = Kb::new("options")?;
    for command in [
        "record ticket T-1 --title T --field=n:integer=1",
        "record --field n:integer=1 investigation --title T",
        "record link owned-by sample team --field n:integer=1",
        "record decision --title T --target-source src --field=n:integer=1",
        "propose --field=n:integer=1 ticket T-1 --title T --tracked",
        "propose investigation --title T --field n:integer=1 --local",
        "propose asset sample --field=n:integer=1 --local",
        "propose --field n:integer=1 asset sample --tracked",
        "find --where n<=1 --field=n:integer=1",
    ] {
        let args: Vec<_> = command.split_ascii_whitespace().collect();
        kb.reject(&args, 1, &["--field"])?;
    }
    let proposal = kb.run(&["propose", "--help"], 0)?;
    assert!(!proposal.contains("--field"), "{proposal}");
    for (verb, kind) in [
        ("record", "ticket"),
        ("propose", "ticket"),
        ("propose", "asset"),
        ("record", "asset"),
    ] {
        let help = kb.run(&[verb, kind, "--help"], 0)?;
        if verb == "propose" {
            assert!(!help.contains("--field"), "{help}");
        }
        let shown = help
            .lines()
            .any(|line| line.split_whitespace().next() == Some("--field"));
        assert_eq!(shown, (verb, kind) == ("record", "asset"), "{help}");
    }
    Ok(())
}
