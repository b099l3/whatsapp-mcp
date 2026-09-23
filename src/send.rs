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

pub fn status() -> Value {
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
        return Err(format!(
            "WhatsApp send helper failed before a result; check chat before retrying: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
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
