import type { Metadata } from "next";
import { CreateAppDialog } from "@/components/(app)/developer/apps/create-app-dialog";
import { DeveloperAppList } from "@/components/(app)/developer/apps/developer-app-list";
import { Heading } from "@/components/ui/heading";
import { Text } from "@/components/ui/text";
import { getDeveloperApps } from "@/lib/(app)/get-developer-apps";

// @next-codemod-ignore Cache Components adoption: this segment temporarily allows blocking.
// Remove this opt-out after verifying the segment passes validation without it.
// See: https://nextjs.org/docs/app/guides/migrating-to-cache-components
export const instant = false;

export const metadata: Metadata = { title: "Developer Apps" };

export default async function Page() {
  const apps = await getDeveloperApps();

  return (
    <div className="space-y-8">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <Heading>Apps</Heading>
          <Text>Register and manage your ROK Battles integrations.</Text>
        </div>
        <CreateAppDialog />
      </div>
      <DeveloperAppList apps={apps} />
    </div>
  );
}
