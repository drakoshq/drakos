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
            const { clearsInSeconds } = await backend.copySecretKey();
            toast("Copied Secret Key", `· clears in ${clearsInSeconds}s`);
          }}
        />
      </div>
      <Button
        full
        icon="download"
        style={{ marginTop: 16 }}
        onClick={async () => {
          if ((await backend.saveEmergencyKit()) === "saved") toast("Saved Emergency Kit");
        }}
      >
        Download Emergency Kit
      </Button>
      <div style={{ marginTop: 20 }}>
        <Checkbox checked={saved} onChange={setSaved} label="I've saved it somewhere safe" />
      </div>
      <Button
        variant="primary"
        full
        disabled={!saved}
        style={{ marginTop: 20 }}
        onClick={async () => {
          await backend.kitSaved().catch(() => {});
          navigate({ name: "secrets", project: lastProject });
        }}
      >
        Open vault
      </Button>
    </Center>
  );
}
