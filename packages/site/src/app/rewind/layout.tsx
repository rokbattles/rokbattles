import type { Metadata } from "next";
import { Cinzel, Great_Vibes, Inter } from "next/font/google";
import type { ReactNode } from "react";

const display = Cinzel({ subsets: ["latin"], weight: "700", variable: "--display" });
const script = Great_Vibes({ subsets: ["latin"], weight: "400", variable: "--script" });
const sans = Inter({ subsets: ["latin"] });

export const metadata: Metadata = { metadataBase: new URL("https://rokbattles.com") };

export default function RewindLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en">
      <body
        style={{ margin: 0, background: "#050d28" }}
        className={`${display.variable} ${script.variable} ${sans.className}`}
      >
        {children}
      </body>
    </html>
  );
}
