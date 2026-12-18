"use client";

import { useEffect, useRef } from "react";
import maplibregl from "maplibre-gl";
import "maplibre-gl/dist/maplibre-gl.css";
import type { TrackingDrone } from "@/lib/types";

interface RoutePoint { lat: number; lng: number }

interface Props {
  drones: TrackingDrone[];
  selectedId?: string | null;
  onSelect?: (id: string) => void;
  route?: RoutePoint[];
  waypoints?: RoutePoint[];
  geofences?: { center_lat: number; center_lng: number; radius_m: number; name: string; max_altitude_m?: number }[];
  interactive?: boolean;
  onMapClick?: (lat: number, lng: number) => void;
  baseLayer?: "street" | "satellite";
  height?: string;
}

function circlePolygon(lat: number, lng: number, radiusM: number, points = 48): [number, number][] {
  const pts: [number, number][] = [];
  for (let i = 0; i <= points; i++) {
    const a = (i / points) * Math.PI * 2;
    const dLat = (radiusM * Math.cos(a)) / 111320;
    const dLng = (radiusM * Math.sin(a)) / (111320 * Math.cos((lat * Math.PI) / 180));
    pts.push([lng + dLng, lat + dLat]);
  }
  return pts;
}

export default function FleetMap({ drones, selectedId, onSelect, route, waypoints, geofences, interactive = true, onMapClick, baseLayer = "street", height = "100%" }: Props) {
  const containerRef = useRef<HTMLDivElement>(null);
  const mapRef = useRef<maplibregl.Map | null>(null);
  const markersRef = useRef<maplibregl.Marker[]>([]);
  const firstRef = useRef(true);
  const cbRef = useRef({ onSelect, onMapClick });
  cbRef.current = { onSelect, onMapClick };

  // init once
  useEffect(() => {
    if (!containerRef.current || mapRef.current) return;
    const map = new maplibregl.Map({
      container: containerRef.current,
      style: {
        version: 8,
        sources: {
          street: { type: "raster", tiles: ["https://tile.openstreetmap.org/{z}/{x}/{y}.png"], tileSize: 256, attribution: "© OpenStreetMap contributors" },
          satellite: { type: "raster", tiles: ["https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}"], tileSize: 256, attribution: "Esri World Imagery" },
        },
        layers: [
          { id: "street", type: "raster", source: "street", layout: { visibility: baseLayer === "street" ? "visible" : "none" } },
          { id: "satellite", type: "raster", source: "satellite", layout: { visibility: baseLayer === "satellite" ? "visible" : "none" } },
        ],
      },
      center: [-0.1278, 51.5074],
      zoom: 12,
      attributionControl: false,
    });
    map.addControl(new maplibregl.NavigationControl({ visualizePitch: false }), "bottom-right");
    map.addControl(new maplibregl.AttributionControl({ compact: true }), "bottom-left");
    map.on("click", (e) => {
      if (cbRef.current.onMapClick) cbRef.current.onMapClick(e.lngLat.lat, e.lngLat.lng);
    });
    mapRef.current = map;
    firstRef.current = true;
    return () => {
      map.remove();
      mapRef.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // base layer switch
  useEffect(() => {
    const map = mapRef.current;
    if (!map || !map.isStyleLoaded()) return;
    if (map.getLayer("street")) map.setLayoutProperty("street", "visibility", baseLayer === "street" ? "visible" : "none");
    if (map.getLayer("satellite")) map.setLayoutProperty("satellite", "visibility", baseLayer === "satellite" ? "visible" : "none");
  }, [baseLayer, drones]);

  // overlays + markers refresh
  useEffect(() => {
    const map = mapRef.current;
    if (!map) return;
    const apply = () => {
      // geofences
      if (map.getSource("geofences")) map.removeLayer("geofences-fill"), map.removeLayer("geofences-line"), map.removeSource("geofences");
      if (geofences && geofences.length) {
        map.addSource("geofences", {
          type: "geojson",
          data: { type: "FeatureCollection", features: geofences.map((g) => ({ type: "Feature", properties: { name: g.name }, geometry: { type: "Polygon", coordinates: [circlePolygon(g.center_lat, g.center_lng, g.radius_m)] } })) },
        } as never);
        map.addLayer({ id: "geofences-fill", type: "fill", source: "geofences", paint: { "fill-color": "#f97316", "fill-opacity": 0.07 } });
        map.addLayer({ id: "geofences-line", type: "line", source: "geofences", paint: { "line-color": "#f97316", "line-width": 1.5, "line-dasharray": [3, 2] } });
      }
      // flown route
      if (map.getSource("route")) map.removeLayer("route-line"), map.removeSource("route");
      if (route && route.length > 1) {
        map.addSource("route", { type: "geojson", data: { type: "Feature", properties: {}, geometry: { type: "LineString", coordinates: route.map((p) => [p.lng, p.lat]) } } } as never);
        map.addLayer({ id: "route-line", type: "line", source: "route", paint: { "line-color": "#4ade80", "line-width": 2.5 } });
      }
      // mission waypoints
      if (map.getSource("waypoints")) map.removeLayer("waypoints-line"), map.removeLayer("waypoints-points"), map.removeSource("waypoints");
      if (waypoints && waypoints.length) {
        map.addSource("waypoints", {
          type: "geojson",
          data: {
            type: "FeatureCollection",
            features: [
              ...(waypoints.length > 1 ? [{ type: "Feature", properties: {}, geometry: { type: "LineString", coordinates: waypoints.map((p) => [p.lng, p.lat]) } }] : []),
              ...waypoints.map((p, i) => ({ type: "Feature", properties: { i }, geometry: { type: "Point", coordinates: [p.lng, p.lat] } })),
            ] as never,
          },
        } as never);
        if (waypoints.length > 1) map.addLayer({ id: "waypoints-line", type: "line", source: "waypoints", filter: ["==", ["geometry-type"], "LineString"], paint: { "line-color": "#f97316", "line-width": 2, "line-dasharray": [2, 1.2] } });
        map.addLayer({ id: "waypoints-points", type: "circle", source: "waypoints", filter: ["==", ["geometry-type"], "Point"], paint: { "circle-radius": 6, "circle-color": "#f97316", "circle-stroke-width": 2, "circle-stroke-color": "#fff" } });
      }

      // markers
      markersRef.current.forEach((m) => m.remove());
      markersRef.current = [];
      const withPos = drones.filter((d) => d.lat !== null && d.lng !== null);
      for (const d of withPos) {
        const el = document.createElement("div");
        const selected = d.id === selectedId;
        const flying = d.status === "IN_FLIGHT";
        el.className = "drone-marker";
        el.innerHTML = `
          <div style="display:flex;flex-direction:column;align-items:center;gap:2px;cursor:pointer">
            <div style="background:rgba(4,6,6,.94);border:1px solid ${selected ? "#f97316" : "rgba(255,255,255,.32)"};color:#fff;font-size:10px;padding:2px 6px;border-radius:999px;white-space:nowrap">${d.drone_code}${d.integration_type === "SIMULATION" ? " · SIM" : ""}</div>
            <div style="width:26px;height:26px;border-radius:999px;background:${flying ? "#041c12" : "#0c0f12"};border:2px solid ${selected ? "#f97316" : flying ? "#4ade80" : "#a1a1aa"};display:flex;align-items:center;justify-content:center;color:#fff;font-size:12px;box-shadow:0 2px 8px rgba(0,0,0,.5)">▲</div>
          </div>`;
        el.addEventListener("click", (ev) => {
          ev.stopPropagation();
          cbRef.current.onSelect?.(d.id);
        });
        const marker = new maplibregl.Marker({ element: el, anchor: "bottom" })
          .setLngLat([d.lng as number, d.lat as number])
          .addTo(map);
        markersRef.current.push(marker);
      }
      if (firstRef.current && withPos.length) {
        firstRef.current = false;
        if (withPos.length === 1) map.easeTo({ center: [withPos[0].lng as number, withPos[0].lat as number], zoom: 14 });
        else {
          const bounds = new maplibregl.LngLatBounds();
          withPos.forEach((d) => bounds.extend([d.lng as number, d.lat as number]));
          map.fitBounds(bounds, { padding: 60, maxZoom: 14 });
        }
      }
    };
    if (map.isStyleLoaded()) apply();
    else map.once("load", apply);
  }, [drones, selectedId, route, waypoints, geofences]);

  // focus selected
  useEffect(() => {
    const map = mapRef.current;
    if (!map || !selectedId) return;
    const d = drones.find((x) => x.id === selectedId);
    if (d && d.lat !== null && d.lng !== null) map.easeTo({ center: [d.lng, d.lat], zoom: Math.max(map.getZoom(), 14) });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedId]);

  return <div ref={containerRef} style={{ height, width: "100%" }} className={interactive ? "" : "pointer-events-none"} />;
}
