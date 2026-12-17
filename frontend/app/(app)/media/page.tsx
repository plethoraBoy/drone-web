"use client";

import { useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Image as ImageIcon, Upload, Trash2, Download, Search } from "lucide-react";
import { api } from "@/lib/api";
import { useAuthStore } from "@/stores/auth";
import { Panel, Loading, ErrorState, Empty, PrimaryBtn, GhostBtn, fmtDate } from "@/components/ui";

export default function MediaPage() {
  const qc = useQueryClient();
  const token = useAuthStore((s) => s.accessToken);
  const fileRef = useRef<HTMLInputElement>(null);
  const [q, setQ] = useState("");
  const [kind, setKind] = useState("");
  const [droneId, setDroneId] = useState("");
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);

  const mediaQ = useQuery({ queryKey: ["media", q, kind, droneId], queryFn: () => api.media({ q, kind, drone_id: droneId, page_size: 60 }) });
  const dronesQ = useQuery({ queryKey: ["drones-all"], queryFn: () => api.drones({ page_size: 100 }) });

  const del = useMutation({
    mutationFn: (id: string) => api.deleteMedia(id),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["media"] }),
  });

  const onFile = async (file: File) => {
    setBusy(true);
    setMsg(null);
    try {
      const buf = new Uint8Array(await file.arrayBuffer());
      let binary = "";
      buf.forEach((b) => { binary += String.fromCharCode(b); });
      const b64 = btoa(binary);
      const res = (await fetch(`${process.env.NEXT_PUBLIC_API_URL ?? "http://localhost:8010/api/v1"}/media`, {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: `Bearer ${token}` },
        body: JSON.stringify({
          name: file.name,
          mime_type: file.type || "application/octet-stream",
          kind: file.type.startsWith("video") ? "video" : file.type.startsWith("image") ? "image" : "attachment",
          drone_id: droneId || undefined,
          content_base64: b64,
          metadata: { uploaded_from: "media-gallery" },
        }),
      }).then(async (r) => {
        if (!r.ok) throw new Error(`upload failed (${r.status})`);
        return r.json();
      })) as { data?: { id: string } };
      setMsg(`Stored "${file.name}" (${(file.size / 1024).toFixed(1)} KB) as ${res.data?.id ?? "file"}.`);
      qc.invalidateQueries({ queryKey: ["media"] });
    } catch (e) {
      setMsg(`Upload failed: ${e instanceof Error ? e.message : "error"}`);
    } finally {
      setBusy(false);
    }
  };

  const items = mediaQ.data?.items ?? [];

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="flex items-center gap-2 text-2xl font-semibold tracking-tight"><ImageIcon className="h-6 w-6 text-orange-400" /> Media Gallery</h1>
          <p className="text-sm text-zinc-400">Images, video, flight logs and mission attachments. Files are stored on the media volume (MinIO-ready) with metadata in PostgreSQL.</p>
        </div>
        <div>
          <input ref={fileRef} type="file" className="hidden" onChange={(e) => e.target.files?.[0] && onFile(e.target.files[0])} />
          <PrimaryBtn disabled={busy} onClick={() => fileRef.current?.click()}><Upload className="h-4 w-4" /> {busy ? "Uploading…" : "Upload file"}</PrimaryBtn>
        </div>
      </div>

      {msg && <p className="rounded-xl border border-white/10 bg-white/5 px-4 py-2.5 text-sm text-zinc-200">{msg}</p>}

      <Panel>
        <div className="flex flex-wrap gap-3">
          <div className="relative min-w-[220px] flex-1">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-zinc-500" />
            <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search files…" className="w-full rounded-lg border border-white/10 bg-black/40 py-2 pl-9 pr-3 text-sm outline-none focus:border-orange-400/60" />
          </div>
          <select value={kind} onChange={(e) => setKind(e.target.value)} className="rounded-lg border border-white/10 bg-black/40 px-3 py-2 text-sm outline-none">
            <option value="">All types</option>
            {["image", "video", "log", "sensor", "attachment", "report"].map((k) => <option key={k} value={k}>{k}</option>)}
          </select>
          <select value={droneId} onChange={(e) => setDroneId(e.target.value)} className="rounded-lg border border-white/10 bg-black/40 px-3 py-2 text-sm outline-none">
            <option value="">All drones</option>
            {(dronesQ.data?.items ?? []).map((d) => <option key={d.id} value={d.id}>{d.name}</option>)}
          </select>
        </div>
      </Panel>

      {mediaQ.isLoading ? <Loading /> : mediaQ.error ? <ErrorState error={mediaQ.error} onRetry={() => mediaQ.refetch()} /> : (
        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
          {items.map((m) => (
            <div key={m.id as string} className="group rounded-2xl border border-white/10 bg-white/[0.04] p-3">
              <div className="mb-2 flex h-28 items-center justify-center rounded-xl bg-black/40">
                {String(m.kind) === "image" ? <ImageIcon className="h-8 w-8 text-zinc-500" /> : <span className="text-[11px] font-bold uppercase tracking-wider text-zinc-500">{String(m.kind)}</span>}
              </div>
              <p className="truncate text-sm font-medium" title={String(m.name)}>{String(m.name)}</p>
              <p className="text-[11px] text-zinc-500">{String(m.drone_name ?? "—")} · {((Number(m.size_bytes) || 0) / 1024).toFixed(1)} KB · {fmtDate(m.created_at as string)}</p>
              <div className="mt-2 flex gap-1.5">
                <a href={api.mediaDownloadUrl(m.id as string)} target="_blank" rel="noreferrer" className="inline-flex items-center gap-1 rounded-lg border border-white/15 bg-white/5 px-2.5 py-1.5 text-[11px] hover:bg-white/10">
                  <Download className="h-3 w-3" /> Download
                </a>
                <button onClick={() => { if (confirm("Delete this file?")) del.mutate(m.id as string); }} className="inline-flex items-center gap-1 rounded-lg border border-white/15 bg-white/5 px-2.5 py-1.5 text-[11px] text-zinc-300 hover:bg-red-400/10 hover:text-red-300">
                  <Trash2 className="h-3 w-3" /> Delete
                </button>
              </div>
            </div>
          ))}
          {!items.length && <div className="sm:col-span-2 lg:col-span-3 xl:col-span-4"><Panel><Empty label="No media files yet. Upload an image, video or flight log." /></Panel></div>}
        </div>
      )}
    </div>
  );
}
