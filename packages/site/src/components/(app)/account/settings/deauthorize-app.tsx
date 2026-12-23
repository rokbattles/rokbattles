import { useState, useTransition } from "react";
import { Button } from "@/components/ui/button";
import { Text } from "@/components/ui/text";

import { deauthorizeApp } from "@/lib/(app)/authorized-apps";

type DeauthorizeAppProps = {
  id: string;
  name: string;
  onDeauthorized: (id: string) => void;
};

export function DeauthorizeApp({ id, name, onDeauthorized }: DeauthorizeAppProps) {
  const [pending, startTransition] = useTransition();
  const [error, setError] = useState(false);

  function deauthorize() {
    setError(false);

    startTransition(async () => {
      try {
        await deauthorizeApp(id);
        onDeauthorized(id);
      } catch {
        setError(true);
      }
    });
  }

  return (
    <div className="flex items-center justify-end gap-3">
      {error ? <Text role="alert">Could not deauthorize the app. Try again.</Text> : null}
      <Button
        aria-label={`Deauthorize ${name}`}
        disabled={pending}
        onClick={deauthorize}
        outline
        type="button"
      >
        {pending ? "Deauthorizing…" : "Deauthorize"}
      </Button>
    </div>
  );
}
