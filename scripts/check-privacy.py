"""Run against a built binary using synthetic data only. No pairing or real helper."""
import json
import os
import pathlib
import sqlite3
import subprocess
import sys
import tempfile

binary = pathlib.Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as temp:
    root = pathlib.Path(temp)
    db = root / "fixture.sqlite"
    conn = sqlite3.connect(db)
    conn.executescript("""
    CREATE TABLE ZWACHATSESSION(Z_PK INTEGER PRIMARY KEY,ZCONTACTJID TEXT,ZPARTNERNAME TEXT,ZLASTMESSAGEDATE REAL);
    CREATE TABLE ZWAMESSAGE(Z_PK INTEGER PRIMARY KEY,ZCHATSESSION INTEGER,ZTEXT TEXT,ZMESSAGEDATE REAL,ZISFROMME INTEGER);
    INSERT INTO ZWACHATSESSION VALUES(1,'1@test','Visible',1),(2,'2@test','Private',2),(3,NULL,'Legacy',3);
    INSERT INTO ZWAMESSAGE VALUES(1,1,'shared visible',1,0),(2,2,'shared private',2,1),(3,3,'shared legacy',3,0),(4,99,'shared orphan',4,0);
    """)
    conn.close()
    fake = root / "fake"
    fake.write_text("#!/bin/sh\ntouch invoked\nexit 1\n")
    fake.chmod(0o700)

    def call(name, excluded='["2@test","ZWACHATSESSION:3"]', **args):
        req = dict(jsonrpc="2.0", id=1, method="tools/call",
                   params=dict(name=name, arguments=args))
        if name == "list":
            req.update(method="tools/list", params={})
        env = dict(HOME=temp, PATH="/usr/bin:/bin", WHATSAPP_CHAT_DB=str(db),
                   WHATSAPP_SEND_HELPER=str(fake), WHATSAPP_EXCLUDE_JSON=excluded)
        result = subprocess.run([str(binary)], input=json.dumps(req)+"\n", cwd=temp,
                                env=env, capture_output=True, check=True, timeout=10, text=True)
        return json.loads(result.stdout)

    def read(name, **args):
        result = call(name, **args)["result"]
        assert not result["isError"], result
        return result["structuredContent"]

    assert not any(t["name"]=="send_message" for t in call("list")["result"]["tools"])
    assert "error" in call("send_message", recipient_jid="1@test", text="test")
    assert not read("whatsapp_status")["send_ready"]
    assert not (root / "invoked").exists()
    assert read("find_chats", excluded="[]")["count"] == 3
    assert read("find_chats", query="Private")["count"] == 0
    assert read("find_chats", limit=1)["chats"][0]["id"] == "1@test"
    assert read("search_messages", query="shared")["count"] == 1
    assert read("read_messages", chat_id="1@test")["messages"][0]["text"] == "shared visible"
    for key in ("2@test","ZWACHATSESSION:2","ZWACHATSESSION:3"):
        assert read("read_messages", chat_id=key)["count"] == 0
        assert read("search_messages", query="shared", chat_id=key)["count"] == 0
    assert call("find_chats", excluded="invalid")["result"]["isError"]
    print("Privacy checks passed")
