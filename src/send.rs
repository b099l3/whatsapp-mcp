use serde_json::{Value, json};
use std::{
    env,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn helper_path() -> Result<std::path::PathBuf, String> {
    let path = match env::var_os("WHATSAPP_SEND_HELPER") {
        Some(path) => std::path::PathBuf::from(path),
        None => env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("whatsapp-send"),
    };
    if !path.is_absolute() {
        return Err("WHATSAPP_SEND_HELPER must be an absolute path".into());
    }
    Ok(path)
}

pub fn enabled() -> bool {
    cfg!(target_os = "macos") && env::var("WHATSAPP_ENABLE_SEND").as_deref() == Ok("1")
}

// Use fixed source and pipe data separately. No message text in process arguments.
fn approve(jid: &str, body: &str) -> Result<(), String> {
    if !enabled()
        || !jid.chars().all(|c| c.is_ascii_graphic())
        || body.chars().count() > 500
        || body.lines().count() > 12
        || body.chars().any(|c| {
            (c.is_control() && c != '\n')
                || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
    {
        return Err("Sending disabled or text unsuitable for preview".into());
    }
    let script = r#"
ObjC.import('Foundation')
const bytes = $.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile
const data = JSON.parse(ObjC.unwrap($.NSString.alloc.initWithDataEncoding(bytes, $.NSUTF8StringEncoding)))
const app = Application.currentApplication()
app.includeStandardAdditions = true
const result = app.displayDialog("Recipient: " + data.jid + "\n\n" + data.text, {
    withTitle: "WhatsApp to " + data.jid,
    buttons: ["Cancel", "Send"], defaultButton: "Cancel",
    cancelButton: "Cancel", givingUpAfter: 60
})
result.buttonReturned === "Send" && !result.gaveUp ? "approved" : "denied"
"#;
    let mut child = Command::new("/usr/bin/osascript")
        .args(["-l", "JavaScript", "-e", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Approval unavailable")?;
    let mut input = child.stdin.take().ok_or("Missing approval input")?;
    let written = serde_json::to_writer(&mut input, &json!({"jid":jid,"text":body}));
    drop(input);
    let output = child.wait_with_output().map_err(|_| "Approval failed")?;
    if written.is_err() || !output.status.success() || output.stdout != b"approved\n" {
        return Err("Send cancelled or approval unavailable".into());
    }
    Ok(())
}

pub fn status() -> Value {
    if !enabled() {
        return json!({"send_supported":false,"send_ready":false});
    }
    let helper = match helper_path() {
        Ok(helper) => helper,
        Err(e) => return json!({"send_supported":false,"send_ready":false,"send_error":e}),
    };
    let output = match Command::new(helper).arg("status").output() {
        Ok(output) if output.status.success() => output,
        Ok(_) => {
            return json!({"send_supported":false,"send_ready":false,"send_error":"WhatsApp send helper status failed"});
        }
        Err(e) => {
            return json!({"send_supported":false,"send_ready":false,"send_error":format!("Cannot start send helper: {e}")});
        }
    };
    let Ok(result) = serde_json::from_slice::<Value>(&output.stdout) else {
        return json!({"send_supported":false,"send_ready":false,"send_error":"Invalid send helper status"});
    };
    json!({"send_supported":true,"send_ready":result["outcome"] == "linked",
        "send_account_jid":result["recipient_jid"], "send_error":result["error"]})
}

pub fn call(path: &Path, args: &Value) -> Result<Value, String> {
    let jid = args
        .get("recipient_jid")
        .and_then(Value::as_str)
        .ok_or("recipient_jid must be an exact chat JID from find_chats")?;
    let body = args
        .get("text")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty() && s.len() <= 10000)
        .ok_or("text must be a nonempty string of at most 10000 bytes")?;
    if !crate::store::chat_exists(path, jid)? {
        return Err("recipient_jid is not an exact JID in the local WhatsApp chats; use find_chats to select it".into());
    }
    if status()["send_ready"] != true {
        return Err("Sending disabled or unpaired".into());
    }
    approve(jid, body)?;
    let helper = helper_path()?;
    let mut child = Command::new(helper)
        .arg("send")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Cannot start WhatsApp send helper: {e}"))?;
    let request = json!({"recipient_jid":jid,"text":body});
    let data = serde_json::to_vec(&request).map_err(|e| e.to_string())?;
    child
        .stdin
        .take()
        .ok_or("Cannot write to WhatsApp send helper")?
        .write_all(&data)
        .map_err(|e| format!("Cannot write to WhatsApp send helper: {e}"))?;
    let output = child
        .wait_with_output()
        .map_err(|e| format!("Cannot wait for WhatsApp send helper: {e}"))?;
    if !output.status.success() {
        return Err("Send outcome unknown. Check the chat before retrying.".into());
    }
    let response: Value = serde_json::from_slice(&output.stdout).map_err(|_| {
        "WhatsApp send helper returned an invalid result; check chat before retrying".to_string()
    })?;
    if response.get("accepted").and_then(Value::as_bool).is_none() {
        return Err(
            "WhatsApp send helper omitted acceptance status; check chat before retrying".into(),
        );
    }
    Ok(response)
}
