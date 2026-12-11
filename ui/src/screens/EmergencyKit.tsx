import { useState } from "react";
import { useApp } from "../app/AppContext";
import { useToast } from "../app/toast";
import { useBackend } from "../backend/context";
import { useLastProject } from "../shell/Shell";
import { Button, IconButton } from "../components/Button";
import { Checkbox } from "../components/Checkbox";
import { Center } from "./Unlock";

export function EmergencyKit() {
  const { secretKey, navigate } = useApp();
  const backend = useBackend();
  const { lastProject } = useLastProject();
  const toast = useToast();
  const [saved, setSaved] = useState(false);
  // The checkbox alone isn't a copy: the Kit must be saved or the key copied first.
  const [keyOut, setKeyOut] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const groups = (secretKey ?? "").split("-");
  const shown = groups.slice(0, 3).join("-") + "-";
  const hidden = groups.slice(3).map((g) => "•".repeat(g.length)).join("-");

  return (
    <Center width={400}>
      <div className="l13 dim" style={{ marginBottom: 8 }}>
        Step 2 of 2
      </div>
      <h1 className="h24">Save your Emergency Kit</h1>
      <div className="l14 muted" style={{ margin: "6px 0 24px" }}>
        Your Secret Key and password open the vault on a new device.
      </div>
      <span className="flabel">Secret Key</span>
      <div className="input">
        <span className="v" style={{ letterSpacing: ".04em" }}>
          {shown}
          <span className="mask">{hidden}</span>
        </span>
        <IconButton
          small
          icon="copy"
          label="Copy Secret Key"
          onClick={async () => {
            try {
              const { clearsInSeconds } = await backend.copySecretKey();
              setKeyOut(true);
              setError(null);
              toast("Copied Secret Key", `· clears in ${clearsInSeconds}s`);
            } catch {
              setError("Couldn't copy the Secret Key");
            }
          }}
        />
      </div>
      <Button
        full
        icon="download"
        style={{ marginTop: 16 }}
        onClick={async () => {
          try {
            // Cancelling the dialog is not an error.
            if ((await backend.saveEmergencyKit()) !== "saved") return;
            setKeyOut(true);
            setError(null);
            toast("Saved Emergency Kit");
          } catch {
            setError("Couldn't save the Emergency Kit");
          }
        }}
      >
        Download Emergency Kit
      </Button>
      {error && (
        <div className="ferr" role="alert">
          {error}
        </div>
      )}
      <div style={{ marginTop: 20 }}>
        <Checkbox checked={saved} onChange={setSaved} label="I've saved it somewhere safe" />
      </div>
      <Button
        variant="primary"
        full
        disabled={!saved || !keyOut}
        style={{ marginTop: 20 }}
        onClick={async () => {
          try {
            await backend.kitSaved();
          } catch (e) {
            return setError(e instanceof Error ? e.message : "Something went wrong");
          }
          navigate({ name: "secrets", project: lastProject });
        }}
      >
        Open vault
      </Button>
    </Center>
  );
}
