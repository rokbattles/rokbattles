export type BillingAction = "monthly" | "annual" | "portal";
export type BillingStatus = {
  state: "inactive" | "pending" | "active" | "review";
  pro: boolean;
  portal: boolean;
  resume: "monthly" | "annual" | null;
};

const endpoint = "/proxy/v1/billing";

export async function billingStatus(signal: AbortSignal): Promise<BillingStatus> {
  const response = await fetch(endpoint, {
    cache: "no-store",
    redirect: "error",
    signal: AbortSignal.any([signal, AbortSignal.timeout(10000)]),
  });
  if (!response.ok) throw new Error("Billing unavailable");
  const status = await response.json();
  if (
    !["inactive", "pending", "active", "review"].includes(status?.state) ||
    typeof status.pro !== "boolean" ||
    typeof status.portal !== "boolean" ||
    ![null, "monthly", "annual"].includes(status.resume)
  ) {
    throw new Error("Invalid billing status");
  }
  return status;
}

export async function billingSession(action: BillingAction): Promise<string> {
  const response = await fetch(`${endpoint}/session`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ action }),
    cache: "no-store",
    redirect: "error",
    signal: AbortSignal.timeout(18000),
  });
  if (!response.ok) throw new Error("Billing unavailable");
  const url = new URL((await response.json()).url);
  const origin = action === "portal" ? "https://billing.stripe.com" : "https://checkout.stripe.com";
  if (url.origin !== origin || url.username || url.password) {
    throw new Error("Invalid billing destination");
  }
  return url.href;
}
