import type { Metadata } from "next";
import Link from "next/link";
import "./globals.css";

export const metadata: Metadata = {
  title: "riode",
  description: "Documentation for the riode layout engine.",
};

export default function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  return (
    <html lang="en">
      <body>
        <nav className="flex items-center gap-6 px-10 h-12 border-b border-neutral-200 text-sm">
          <Link href="/" className="font-semibold">riode</Link>
          <Link href="/docs" className="text-neutral-600 hover:text-neutral-900">Documentation</Link>
          <Link href="/libs" className="text-neutral-600 hover:text-neutral-900">Libraries</Link>
        </nav>
        {children}
      </body>
    </html>
  );
}
