import TermsOfService from "@/content/legal/terms-of-service.md";
import { termsOfService } from "@/content/metadata";
import { LegalDocument } from "../legal-document";

export const instant = true;
export const ensureStatic = "navigation";

export const metadata = {
  title: termsOfService.title,
  description: termsOfService.description,
};

export default function TermsOfServicePage() {
  return <LegalDocument Content={TermsOfService} title={metadata.title} />;
}
