"use client";

import { Button } from "@/components/ui/button";
import { Heading } from "@/components/ui/heading";
import { Text } from "@/components/ui/text";

export default function DeveloperAppsError({ retry }: { retry: () => void }) {
  return (
    <section className="space-y-4">
      <Heading>Developer Apps</Heading>
      <Text role="alert">We couldn’t load your app information.</Text>
      <Button outline onClick={() => retry()}>
        Try again
      </Button>
    </section>
  );
}
