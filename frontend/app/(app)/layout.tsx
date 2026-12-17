import { Shell } from "@/components/Shell";
import { ReactNode } from "react";

export default function AppLayout({ children }: { children: ReactNode }) {
  return <Shell>{children}</Shell>;
}
