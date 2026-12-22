import { Text } from "@/components/ui/text";

export function ReportStatusMessage({ message }: { message: string }) {
  return (
    <Text role="status" aria-live="polite">
      {message}
    </Text>
  );
}
