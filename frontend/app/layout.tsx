import type { Metadata } from "next";
import { Inter } from "next/font/google";
import "./globals.css";
import { Providers } from "./providers";

const inter = Inter({
  subsets: ["latin"],
  weight: ["300", "400", "500", "600", "700", "800"],
  variable: "--font-inter",
  display: "swap",
});

export const metadata: Metadata = {
  title: "AeroOps — Drone Operations Platform",
  description: "Centralized drone fleet management, live tracking, telemetry and authorized flight control.",
};

// Applies the persisted theme before first paint so light-theme users never
// see a dark flash while React hydrates.
const themeBootstrap = `try{var s=JSON.parse(localStorage.getItem("drone-platform-theme")||"{}");if(s&&s.state&&s.state.theme)document.documentElement.dataset.theme=s.state.theme}catch(e){}`;

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en" className={inter.variable} suppressHydrationWarning>
      <body>
        <script dangerouslySetInnerHTML={{ __html: themeBootstrap }} />
        <Providers>{children}</Providers>
      </body>
    </html>
  );
}
