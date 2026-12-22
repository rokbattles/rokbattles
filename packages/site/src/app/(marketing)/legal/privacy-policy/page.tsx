import PrivacyPolicy from "@/content/legal/privacy-policy.md";
import { privacyPolicy } from "@/content/metadata";
import { LegalDocument } from "../legal-document";

export const instant = true;
export const ensureStatic = "navigation";

export const metadata = {
  title: privacyPolicy.title,
  description: privacyPolicy.description,
};

export default function PrivacyPolicyPage() {
  return <LegalDocument Content={PrivacyPolicy} title={metadata.title} />;
}
