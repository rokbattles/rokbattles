import { AccountOlympianArenaTable } from "@/components/olympian-arena/olympian-arena-table";
import { requireCurrentUserWithGovernor } from "@/lib/require-user";

export const instant = false;

export default async function Page() {
  await requireCurrentUserWithGovernor();

  return <AccountOlympianArenaTable />;
}
