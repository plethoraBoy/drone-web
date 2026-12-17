import { create } from "zustand";
import { persist } from "zustand/middleware";

interface AuthState {
  accessToken: string | null;
  refreshToken: string | null;
  email: string | null;
  role: string | null;
  orgId: string | null;
  selectedDroneId: string | null;
  setSession: (s: { access_token: string; refresh_token: string; user: { email: string; role: string; organization_id: string } }) => void;
  setAccessToken: (t: string) => void;
  setTokens: (access: string, refresh: string) => void;
  clear: () => void;
  selectDrone: (id: string | null) => void;
}

export const useAuthStore = create<AuthState>()(
  persist(
    (set) => ({
      accessToken: null,
      refreshToken: null,
      email: null,
      role: null,
      orgId: null,
      selectedDroneId: null,
      setSession: (s) =>
        set({ accessToken: s.access_token, refreshToken: s.refresh_token, email: s.user.email, role: s.user.role, orgId: s.user.organization_id }),
      setAccessToken: (t) => set({ accessToken: t }),
      setTokens: (accessToken, refreshToken) => set({ accessToken, refreshToken }),
      clear: () => set({ accessToken: null, refreshToken: null, email: null, role: null, orgId: null, selectedDroneId: null }),
      selectDrone: (id) => set({ selectedDroneId: id }),
    }),
    { name: "drone-platform-auth" },
  ),
);
