import type { Meta, StoryObj } from "storybook-solidjs-vite";
import { action } from "storybook/actions";
import { createStoryAPI, pending, unavailable } from "../../.storybook/fixtures";
import AuthenticationPanel from "./AuthenticationPanel";

const meta = {
  title: "Authentication/AuthenticationPanel",
  component: AuthenticationPanel,
  args: { api: createStoryAPI(), onLogin: action("onLogin") },
  render: (args) => (
    <div style={{ width: "180px" }}>
      <AuthenticationPanel {...args} />
    </div>
  ),
} satisfies Meta<typeof AuthenticationPanel>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Mixed: Story = {};
export const Authenticated: Story = {
  args: { api: createStoryAPI({ auth: async () => ({ status: "authenticated" }) }) },
};
export const RegisteredDevice: Story = {
  args: {
    api: createStoryAPI({
      auth: async () => ({ status: "authenticated" }),
      webauthn: async () => ({ registered: true }),
    }),
  },
};
export const Unauthenticated: Story = {
  args: {
    api: createStoryAPI({
      google: { ...createStoryAPI().google, auth: async () => ({ status: "unauthenticated" }) },
    }),
  },
};
export const CheckPending: Story = {
  args: {
    api: createStoryAPI({
      auth: async () => ({ status: "authenticated" }),
      check: (observe) => pending(observe, "authenticating"),
    }),
  },
};
export const CheckFailed: Story = {
  args: {
    api: createStoryAPI({ auth: async () => ({ status: "authenticated" }), check: unavailable }),
  },
};
