import { create } from "zustand";
import { persist } from "zustand/middleware";

interface SessionUser {
  id?: string;
  email: string;
  role: string;
  organization_id: string | null;
}

interface AuthState {
  /** Profile of the signed-in user. Tokens live in HttpOnly cookies, never here. */
  userId: string | null;
  email: string | null;
  role: string | null;
  orgId: string | null;
  selectedDroneId: string | null;
  /** True once /auth/me has been attempted for this page load. */
  sessionChecked: boolean;
  setSession: (s: { user: SessionUser }) => void;
  setProfile: (u: SessionUser) => void;
  markChecked: () => void;
  clear: () => void;
  selectDrone: (id: string | null) => void;
}

export const useAuthStore = create<AuthState>()(
  persist(
    (set) => ({
      userId: null,
      email: null,
      role: null,
      orgId: null,
      selectedDroneId: null,
      sessionChecked: false,
      setSession: (s) =>
        set({
          userId: s.user.id ?? null,
          email: s.user.email,
          role: s.user.role,
          orgId: s.user.organization_id,
          sessionChecked: true,
        }),
      setProfile: (u) =>
        set({
          userId: u.id ?? null,
          email: u.email,
          role: u.role,
          orgId: u.organization_id,
          sessionChecked: true,
        }),
      markChecked: () => set({ sessionChecked: true }),
      clear: () =>
        set({
          userId: null,
          email: null,
          role: null,
          orgId: null,
          selectedDroneId: null,
          sessionChecked: true,
        }),
      selectDrone: (id) => set({ selectedDroneId: id }),
    }),
    {
      name: "drone-platform-auth",
      version: 2,
      // Only non-sensitive profile data is persisted; anything from older
      // versions (which stored bearer tokens) is dropped on rehydrate.
      partialize: (s) => ({
        userId: s.userId,
        email: s.email,
        role: s.role,
        orgId: s.orgId,
        selectedDroneId: s.selectedDroneId,
      }),
      migrate: (persisted) => {
        const old = (persisted ?? {}) as Record<string, unknown>;
        return {
          userId: (old.userId as string) ?? null,
          email: (old.email as string) ?? null,
          role: (old.role as string) ?? null,
          orgId: (old.orgId as string) ?? null,
          selectedDroneId: (old.selectedDroneId as string) ?? null,
        };
      },
    },
  ),
);
