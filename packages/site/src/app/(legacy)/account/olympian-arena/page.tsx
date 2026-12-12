import { AccountOlympianArenaTable } from "@/components/olympian-arena/olympian-arena-table";
import { Heading, Subheading } from "@/components/ui/heading";
import { requireCurrentUserWithGovernor } from "@/lib/require-user";

export const instant = false;

export default async function Page() {
  await requireCurrentUserWithGovernor();

  return (
    <>
      <Heading>Olympian Arena Reports</Heading>
      <div className="mt-8">
        <Subheading>Live feed (UTC)</Subheading>
      </div>
      <AccountOlympianArenaTable />
    </>
  );
}
