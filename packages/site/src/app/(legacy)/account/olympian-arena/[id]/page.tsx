import { AccountDuelReportView } from "@/components/olympian-arena/duel-report-view";
import { requireCurrentUserWithGovernor } from "@/lib/require-user";

export const instant = false;

export default async function Page({ params }: PageProps<"/account/olympian-arena/[id]">) {
  await requireCurrentUserWithGovernor();
  const { id } = await params;

  return <AccountDuelReportView duelId={id} />;
}
