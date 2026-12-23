import { AccountEmail } from "@/components/(app)/account/settings/account-email";
import { AuthorizedAppsLink } from "@/components/(app)/account/settings/authorized-apps-link";
import { DeleteAccount } from "@/components/(app)/account/settings/delete-account";
import { LoggedInDevicesLink } from "@/components/(app)/account/settings/logged-in-devices-link";
import { ProgramAccess } from "@/components/(app)/account/settings/program-access";
import { SettingsActionRow } from "@/components/(app)/account/settings/settings-action-row";
import { SettingsPage } from "@/components/(app)/account/settings/settings-page";
import { SettingsSection } from "@/components/(app)/account/settings/settings-section";
import { Divider } from "@/components/ui/divider";
import { requireCurrentUser } from "@/lib/require-user";

// @next-codemod-ignore Cache Components adoption: this segment temporarily allows blocking.
// Remove this opt-out after verifying the segment passes validation without it.
// See: https://nextjs.org/docs/app/guides/migrating-to-cache-components
export const instant = false;

export default async function Page() {
  const user = await requireCurrentUser();

  return (
    <SettingsPage>
      <SettingsSection title="Account Info">
        <AccountEmail email={user.email} />
      </SettingsSection>
      <Divider />
      <SettingsSection title="Security">
        <div>
          <LoggedInDevicesLink />
          <AuthorizedAppsLink />
        </div>
      </SettingsSection>
      <Divider />
      <SettingsSection title="Program Access">
        <ProgramAccess user={user} />
      </SettingsSection>
      <Divider />
      <SettingsActionRow
        label="Close your account"
        description="Permanently close your account."
        inset
      >
        <DeleteAccount />
      </SettingsActionRow>
    </SettingsPage>
  );
}
