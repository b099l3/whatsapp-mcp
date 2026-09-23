package main

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"
	"syscall"
	"time"

	_ "github.com/mattn/go-sqlite3"
	"github.com/mdp/qrterminal/v3"
	"go.mau.fi/whatsmeow"
	waE2E "go.mau.fi/whatsmeow/proto/waE2E"
	"go.mau.fi/whatsmeow/store/sqlstore"
	"go.mau.fi/whatsmeow/types"
	"google.golang.org/protobuf/proto"
	"rsc.io/qr"
)

type request struct {
	RecipientJID string `json:"recipient_jid"`
	Text         string `json:"text"`
}

type result struct {
	Accepted     bool   `json:"accepted"`
	RecipientJID string `json:"recipient_jid,omitempty"`
	MessageID    string `json:"message_id,omitempty"`
	Timestamp    string `json:"timestamp,omitempty"`
	Error        string `json:"error,omitempty"`
	Outcome      string `json:"outcome,omitempty"`
}

func sessionPath() (string, error) {
	if value := os.Getenv("WHATSAPP_SEND_SESSION_DB"); value != "" {
		if !filepath.IsAbs(value) {
			return "", errors.New("WHATSAPP_SEND_SESSION_DB must be an absolute path")
		}
		return value, nil
	}
	home, err := os.UserHomeDir()
	if err != nil {
		return "", err
	}
	return filepath.Join(home, "Library", "Application Support", "whatsapp-mcp", "send-session.sqlite"), nil
}

func client(ctx context.Context) (*whatsmeow.Client, func(), error) {
	path, err := sessionPath()
	if err != nil {
		return nil, nil, err
	}
	if err = os.MkdirAll(filepath.Dir(path), 0700); err != nil {
		return nil, nil, err
	}
	container, err := sqlstore.New(ctx, "sqlite3", "file:"+path+"?_foreign_keys=on", nil)
	if err != nil {
		return nil, nil, err
	}
	_ = os.Chmod(path, 0600)
	device, err := container.GetFirstDevice(ctx)
	if err != nil {
		_ = container.Close()
		return nil, nil, err
	}
	cli := whatsmeow.NewClient(device, nil)
	return cli, func() { cli.Disconnect(); _ = container.Close() }, nil
}

func send() result {
	var req request
	input, err := io.ReadAll(io.LimitReader(os.Stdin, 16*1024+1))
	if err != nil || len(input) > 16*1024 || json.Unmarshal(input, &req) != nil {
		return result{Error: "invalid send request", Outcome: "not_sent"}
	}
	if strings.TrimSpace(req.Text) == "" || len(req.Text) > 10000 {
		return result{Error: "text must be 1-10000 bytes", Outcome: "not_sent"}
	}
	jid, err := types.ParseJID(req.RecipientJID)
	if err != nil || jid.String() != req.RecipientJID || (jid.Server != types.GroupServer && jid.Server != types.DefaultUserServer && jid.Server != types.HiddenUserServer) {
		return result{Error: "recipient_jid must be an exact user or group JID", Outcome: "not_sent"}
	}
	ctx, cancel := context.WithTimeout(context.Background(), 35*time.Second)
	defer cancel()
	cli, closeClient, err := client(ctx)
	if err != nil {
		return result{Error: err.Error(), Outcome: "not_sent"}
	}
	defer closeClient()
	if cli.Store.ID == nil {
		return result{Error: "send helper is not linked; run whatsapp-send pair and scan the QR code in WhatsApp Linked Devices", Outcome: "not_sent"}
	}
	if err = cli.Connect(); err != nil {
		return result{Error: "could not connect linked device: " + err.Error(), Outcome: "not_sent"}
	}
	response, err := cli.SendMessage(ctx, jid, &waE2E.Message{Conversation: proto.String(req.Text)})
	if err != nil {
		return result{RecipientJID: req.RecipientJID, Error: "WhatsApp did not acknowledge send: " + err.Error(), Outcome: "unknown; inspect chat before retrying"}
	}
	return result{Accepted: true, RecipientJID: response.Chat.String(), MessageID: response.ID, Timestamp: response.Timestamp.UTC().Format(time.RFC3339), Outcome: "server_acknowledged"}
}

func pair() error {
	ctx, cancel := context.WithTimeout(context.Background(), 3*time.Minute)
	defer cancel()
	cli, closeClient, err := client(ctx)
	if err != nil {
		return err
	}
	defer closeClient()
	if cli.Store.ID != nil {
		fmt.Fprintln(os.Stderr, "A WhatsApp account is already linked. Remove this device in WhatsApp before pairing another account.")
		return nil
	}
	qrChan, err := cli.GetQRChannel(ctx)
	if err != nil {
		return err
	}
	if err = cli.Connect(); err != nil {
		return err
	}
	for event := range qrChan {
		if event.Event == "code" {
			fmt.Fprintln(os.Stderr, "WhatsApp → Linked Devices → Link a device. Scan this QR code:")
			qrterminal.GenerateHalfBlock(event.Code, qr.M, os.Stderr)
		} else if event.Event == "success" {
			fmt.Fprintln(os.Stderr, "Linked WhatsApp send helper successfully.")
			return nil
		} else {
			return fmt.Errorf("WhatsApp pairing ended: %s", event.Event)
		}
	}
	return errors.New("WhatsApp pairing timed out")
}

func status() result {
	path, err := sessionPath()
	if err != nil {
		return result{Error: err.Error(), Outcome: "unavailable"}
	}
	if _, err = os.Stat(path); errors.Is(err, os.ErrNotExist) {
		return result{Outcome: "not_linked"}
	} else if err != nil {
		return result{Error: err.Error(), Outcome: "unavailable"}
	}
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	cli, closeClient, err := client(ctx)
	if err != nil {
		return result{Error: err.Error(), Outcome: "unavailable"}
	}
	defer closeClient()
	if cli.Store.ID == nil {
		return result{Outcome: "not_linked"}
	}
	return result{Outcome: "linked", RecipientJID: cli.Store.ID.String()}
}

func main() {
	syscall.Umask(0077)
	if len(os.Args) != 2 {
		fmt.Fprintln(os.Stderr, "usage: whatsapp-send pair|send|status")
		os.Exit(2)
	}
	switch os.Args[1] {
	case "pair":
		if err := pair(); err != nil {
			fmt.Fprintln(os.Stderr, err)
			os.Exit(1)
		}
	case "send":
		_ = json.NewEncoder(os.Stdout).Encode(send())
	case "status":
		_ = json.NewEncoder(os.Stdout).Encode(status())
	default:
		fmt.Fprintln(os.Stderr, "usage: whatsapp-send pair|send|status")
		os.Exit(2)
	}
}
