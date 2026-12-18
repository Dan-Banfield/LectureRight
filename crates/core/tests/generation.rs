use lectureright_core::{
    generator::{GenerationRequest, GeneratorError, generate_study_note},
    note::NoteSource,
};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, time::Duration};
use tokio::sync::oneshot;

fn request() -> GenerationRequest {
    GenerationRequest {
        lecture_title: "Example".into(),
        module_code: None,
        module_name: "Test".into(),
        lecture_date: None,
        duration_minutes: None,
        source: NoteSource::Sample,
        transcript_text: "private-fixture".into(),
    }
}

// Each script gets its own working files. Check the actual argv and schema
// lifetime in the child, including the repair invocation.
fn cli(dir: &Path, mode: &str) -> String {
    let path = dir.join(mode);
    fs::write(&path,r#"#!/usr/bin/env python3
import sys,json,pathlib,time
exe=pathlib.Path(sys.argv[0])
args=sys.argv[1:]
assert 'private-fixture' not in str(args) and 'private-repair' not in str(args)
assert args[args.index('--input-format')+1]=='stream-json'
assert args[args.index('--output-format')+1]=='stream-json'
schema=pathlib.Path(args[args.index('--json-schema')+1])
assert json.loads(schema.read_text())['properties']['sections']
msg=json.load(sys.stdin)
assert msg['event']=='user'
text=msg['message']['content']
assert len(text.encode())<=120000
repair='PREVIOUS OUTPUT:' in text
assert ('private-repair' if repair else 'private-fixture') in text
with (exe.parent/'schemas').open('a') as f:print(schema,file=f)
if exe.name=='hang' or (exe.name=='cancel-repair' and repair):time.sleep(60)
if exe.name=='fail':sys.exit(7)
print(json.dumps({'event':'step_update','step_update':{'state':'DONE'}}))
result={'status':'SUCCESS','structured_output':{'title':'Example','tldr':'ok','key_takeaways':[],'sections':[],'glossary':[],'self_check':[]}}
if exe.name=='error':result['status']='ERROR'
if exe.name=='oversize':result={'status':'SUCCESS','response':'a'*120001}
if exe.name=='malformed' or (exe.name in ('repair','cancel-repair') and not repair):result={'status':'SUCCESS','response':'private-repair'}
print(json.dumps({'event':'result','result':result}))
"#).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    path.to_str().unwrap().to_owned()
}

fn cleaned(dir: &Path, count: usize) {
    let paths = fs::read_to_string(dir.join("schemas")).unwrap();
    assert_eq!(paths.lines().count(), count);
    for path in paths.lines() {
        assert_eq!(Some(path), paths.lines().next());
        assert!(!Path::new(path).exists());
    }
}

#[tokio::test]
async fn transport_and_repair_are_private_and_cleaned() {
    for mode in [
        "success",
        "repair",
        "error",
        "fail",
        "oversize",
        "malformed",
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let binary = cli(tmp.path(), mode);
        let result = generate_study_note(&binary, "fixture", &request(), None).await;
        match mode {
            "success" | "repair" => assert_eq!(result.unwrap().tldr, "ok"),
            "oversize" => assert!(matches!(result, Err(GeneratorError::RepairTooLarge))),
            _ => assert!(result.is_err(), "{mode}"),
        }
        cleaned(
            tmp.path(),
            if matches!(mode, "repair" | "malformed") {
                2
            } else {
                1
            },
        );
    }
}

#[tokio::test]
async fn cancellation_interrupts_both_turns() {
    for (mode, count) in [("hang", 1), ("cancel-repair", 2)] {
        let tmp = tempfile::tempdir().unwrap();
        let binary = cli(tmp.path(), mode);
        let (tx, rx) = oneshot::channel();
        let task = tokio::spawn(async move {
            generate_study_note(&binary, "fixture", &request(), Some(rx)).await
        });
        tokio::time::timeout(Duration::from_secs(5), async {
            while fs::read_to_string(tmp.path().join("schemas"))
                .unwrap_or_default()
                .lines()
                .count()
                < count
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        tx.send(()).unwrap();
        assert!(matches!(
            tokio::time::timeout(Duration::from_secs(2), task)
                .await
                .unwrap()
                .unwrap(),
            Err(GeneratorError::Cancelled)
        ));
        cleaned(tmp.path(), count);
    }
}

#[tokio::test]
async fn discloses_limits_without_cutting_the_source() {
    for limit in [110_000, 120_000] {
        for length in [limit - 1, limit, limit + 1] {
            let mut req = request();
            req.transcript_text
                .push_str(&"a".repeat(110_000 - req.transcript_text.len() - 1));
            if limit == 110_000 {
                if length == limit {
                    req.transcript_text.push('x')
                }
                if length > limit {
                    req.transcript_text.push('é')
                }
            } else {
                let overhead = lectureright_core::generator::build_distillation_prompt(&req).len();
                req.lecture_title.push_str(&"x".repeat(length - overhead));
            }
            let original = req.transcript_text.clone();
            let tmp = tempfile::tempdir().unwrap();
            let note = generate_study_note(&cli(tmp.path(), "success"), "fixture", &req, None)
                .await
                .unwrap();
            assert_eq!(note.partial_coverage, length > limit, "{limit} {length}");
            assert_eq!(req.transcript_text, original);
        }
    }
}

#[test]
fn generated_blocks_match_serde() {
    let cases: serde_json::Value = serde_json::from_str(include_str!("blocks.json")).unwrap();
    for (classification, valid) in [("valid", true), ("invalid", false)] {
        for block in cases[classification].as_array().unwrap() {
            assert_eq!(
                serde_json::from_value::<lectureright_core::note::NoteBlock>(block.clone()).is_ok(),
                valid,
                "{block}"
            );
        }
    }
}

#[tokio::test]
async fn each_agent_uses_selected_model_and_private_stdin_for_generation_and_repair() {
    use lectureright_core::{
        agents::{AgentKind, LocalAgent},
        generator::generate_with_agent,
    };
    let tmp = tempfile::tempdir().unwrap();
    for kind in AgentKind::ALL
        .into_iter()
        .filter(|kind| *kind != AgentKind::Antigravity)
    {
        let binary = tmp.path().join(kind.command());
        fs::write(&binary, r#"#!/usr/bin/env python3
import sys,json,pathlib
agent=pathlib.Path(sys.argv[0]).name
args=sys.argv[1:]
if agent=='codex':
    assert args[args.index('--model')+1]=='gpt-6.2-sol'
    assert args[args.index('--config')+1]=='model_reasoning_effort=medium'
else:
    assert args[args.index('--model')+1]=='chosen-model'
assert 'private-fixture' not in str(args) and 'private-repair' not in str(args)
text=sys.stdin.read()
assert len(text.encode())<=120000
repair='PREVIOUS OUTPUT:' in text
assert ('private-repair' if repair else 'private-fixture') in text
if agent=='codex':
    schema=json.loads(pathlib.Path(args[args.index('--output-schema')+1]).read_text())
    assert set(schema['required'])==set(schema['properties'])
    assert args[-1]=='-'
elif agent=='claude':
    assert 'sections' in json.loads(args[args.index('--json-schema')+1])['properties']
else:
    assert 'JSON Schema:' in text and 'sections' in text
payload={'title':'Example','tldr':'ok','key_takeaways':[],'sections':[],'glossary':[],'self_check':[]}
response=json.dumps(payload) if repair else 'private-repair'
if agent=='codex':
    print(json.dumps({'type':'item.completed','item':{'type':'agent_message','text':response}}))
    print(json.dumps({'type':'turn.completed'}))
elif agent=='claude':
    print(json.dumps({'type':'result','result':response,'is_error':False}))
elif agent=='gemini':
    print(json.dumps({'response':response}))
elif agent=='opencode':
    print(json.dumps({'type':'text','part':{'text':response}}))
else:
    print(response)
"#).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
        let agent = LocalAgent {
            kind,
            binary: binary.to_str().unwrap().into(),
        };
        let models: &[&str] = if kind == AgentKind::Codex {
            &["gpt-6.2-sol-medium", "gpt-6.2-sol:medium"]
        } else {
            &["chosen-model"]
        };
        for model in models {
            let note = generate_with_agent(&agent, model, &request(), None)
                .await
                .unwrap();
            assert_eq!(note.model, *model);
            assert_eq!(note.tldr, "ok");
        }
    }
}
