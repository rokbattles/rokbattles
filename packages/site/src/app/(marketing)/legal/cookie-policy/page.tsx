import CookiePolicy from "@/content/legal/cookie-policy.md";
import { cookiePolicy } from "@/content/metadata";
import { LegalDocument } from "../legal-document";

export const instant = true;
export const ensureStatic = "navigation";

export const metadata = {
  title: cookiePolicy.title,
  description: cookiePolicy.description,
};

export default function CookiePolicyPage() {
  return <LegalDocument Content={CookiePolicy} title={metadata.title} />;
}
