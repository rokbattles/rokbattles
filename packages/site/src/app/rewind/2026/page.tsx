import type { Metadata } from "next";
import { Rewind } from "@/components/rewind/2026/rewind";

export const metadata: Metadata = {
  title: "2026 Rewind · ROK Battles",
  description: "Our journey through 2026. Happy holidays from ROK Battles!",
};

export default function RewindPage() {
  return <Rewind />;
}
