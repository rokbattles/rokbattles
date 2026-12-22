import { cn } from "cn";
import { ArrowLeft } from "lucide-react";
import type { ComponentProps } from "react";
import { MarkdownDocument } from "@/components/(marketing)/markdown-document";
import { gutter } from "@/components/(marketing)/ui/layout";
import { Link } from "@/components/(marketing)/ui/link";

export function LegalDocument(props: ComponentProps<typeof MarkdownDocument>) {
  return (
    <div className={cn(gutter, "border-b border-white/10 py-10 sm:py-12")}>
      <div className="mx-auto max-w-3xl">
        <Link href="/legal" className="mb-8">
          <ArrowLeft aria-hidden="true" /> All legal documents
        </Link>
        <MarkdownDocument {...props} />
      </div>
    </div>
  );
}
