import { connection } from "next/server";
import { DnsCheck } from "@/components/(marketing)/docs/dns-check";

export async function DnsCheckAvailability() {
  await connection();

  if (process.env.DNS_PROBE_SECRET) {
    return <DnsCheck />;
  }

  return (
    <p className="rounded-sm border border-white/15 bg-white/5 p-5">
      The DNS check is currently unavailable. You can still review the setup steps below.
    </p>
  );
}
