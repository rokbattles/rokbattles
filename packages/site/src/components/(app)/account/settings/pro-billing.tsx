"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { SettingsSection } from "@/components/(app)/account/settings/settings-section";
import { Button } from "@/components/ui/button";
import { Text } from "@/components/ui/text";
import {
  type BillingAction,
  type BillingStatus,
  billingSession,
  billingStatus,
} from "@/lib/(app)/billing";

function message(status: BillingStatus) {
  if (status.state === "review") return "Your billing status is under review.";
  if (status.state === "pending") return "Waiting for payment confirmation. Check again shortly.";
  if (status.pro) return "You have Pro access.";
  if (status.state === "active") return "Your subscription is active. Access is updating.";
  if (status.resume)
    return "You can continue your previous checkout. Payment hasn’t been confirmed.";
  return "Choose a billing period. You’ll see the price and terms on Stripe before you pay.";
}

export function ProBilling() {
  const [status, setStatus] = useState<BillingStatus | null>(null);
  const [error, setError] = useState("");
  const [pending, setPending] = useState<BillingAction | null>(null);
  const request = useRef<AbortController | null>(null);

  const refresh = useCallback(() => {
    request.current?.abort();
    const controller = new AbortController();
    request.current = controller;
    setPending(null);
    setError("");
    setStatus(null);
    billingStatus(controller.signal)
      .then((value) => {
        if (!controller.signal.aborted) setStatus(value);
      })
      .catch(() => {
        if (!controller.signal.aborted) setError("Couldn’t load your subscription.");
      });
  }, []);

  useEffect(() => {
    refresh();
    window.addEventListener("pageshow", refresh);
    return () => {
      request.current?.abort();
      window.removeEventListener("pageshow", refresh);
    };
  }, [refresh]);

  async function open(action: BillingAction) {
    setPending(action);
    setError("");
    try {
      window.location.assign(await billingSession(action));
    } catch {
      setPending(null);
      setError("Couldn’t open Stripe. Refresh your status and try again.");
    }
  }

  const canStart = status?.state === "inactive" && !status.pro;
  return (
    <SettingsSection title="ROK Battles Pro">
      <div className="space-y-3 px-3">
        <Text role="status">{status ? message(status) : error || "Checking subscription…"}</Text>
        {status && error ? <Text role="alert">{error}</Text> : null}
        <div className="flex flex-wrap items-center gap-2">
          {canStart
            ? (["monthly", "annual"] as const).map((plan) =>
                status.resume && status.resume !== plan ? null : (
                  <Button key={plan} disabled={!!pending} onClick={() => open(plan)}>
                    {pending === plan
                      ? "Opening Stripe…"
                      : status.resume
                        ? `Continue ${plan} checkout`
                        : plan === "monthly"
                          ? "Monthly"
                          : "Annual"}
                  </Button>
                )
              )
            : null}
          {status?.portal ? (
            <Button outline disabled={!!pending} onClick={() => open("portal")}>
              {pending === "portal" ? "Opening Stripe…" : "Manage billing"}
            </Button>
          ) : null}
          {status || error ? (
            <Button plain disabled={!!pending} onClick={refresh}>
              Refresh status
            </Button>
          ) : null}
        </div>
      </div>
    </SettingsSection>
  );
}
