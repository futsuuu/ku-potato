import type { Meta, StoryObj } from "storybook-solidjs-vite";
import { action } from "storybook/actions";
import { createStoryAPI, pending, unavailable } from "../../.storybook/fixtures";
import Authentication from "./Authentication";

const meta = {
  title: "Authentication/Authentication",
  component: Authentication,
  args: {
    api: createStoryAPI(),
    title: "統合認証システム",
    onLogin: action("onLogin"),
  },
  render: (args) => (
    <div class="authentication-panel" tabindex="0" style={{ "max-width": "320px" }}>
      <Authentication {...args} />
    </div>
  ),
} satisfies Meta<typeof Authentication>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Unauthenticated: Story = {};
export const Authenticated: Story = {
  args: { api: createStoryAPI({ auth: async () => ({ status: "authenticated" }) }) },
};
export const Unknown: Story = {
  args: { api: createStoryAPI({ auth: async () => ({ status: "unknown" }) }) },
};
export const RegisteredDevice: Story = {
  args: {
    api: createStoryAPI({
      auth: async () => ({ status: "authenticated" }),
      webauthn: async () => ({ registered: true }),
    }),
  },
};
export const SavedDeviceWithoutSession: Story = {
  args: { api: createStoryAPI({ webauthn: async () => ({ registered: true }) }) },
};
export const Checking: Story = {
  args: { api: createStoryAPI({ auth: () => pending() }) },
};
export const Error: Story = {
  args: { api: createStoryAPI({ auth: unavailable }) },
};
export const CheckPending: Story = {
  parameters: {
    docs: {
      description: { story: "Click the check button to keep authentication checking pending." },
    },
  },
  args: {
    api: createStoryAPI({
      auth: async () => ({ status: "unknown" }),
      check: (observe) => pending(observe, "authenticating"),
    }),
  },
};
export const CheckFailed: Story = {
  parameters: {
    docs: {
      description: {
        story:
          "Click the check button to display a check failure, then retry checking or log in with the browser.",
      },
    },
  },
  args: {
    api: createStoryAPI({ auth: async () => ({ status: "authenticated" }), check: unavailable }),
  },
};
export const RegisterPending: Story = {
  parameters: {
    docs: {
      description: {
        story: "Hover over the panel and register a device to show long inline progress.",
      },
    },
  },
  args: {
    api: createStoryAPI({
      auth: async () => ({ status: "authenticated" }),
      register: (observe) => pending(observe, "registering"),
    }),
  },
};
export const LoginPending: Story = {
  parameters: {
    docs: {
      description: { story: "Click the login button to keep authentication pending indefinitely." },
    },
  },
  args: { api: createStoryAPI({ login: (observe) => pending(observe, "authenticating") }) },
};
export const LoginFailed: Story = {
  parameters: {
    docs: { description: { story: "Click the login button to display an authentication error." } },
  },
  args: { api: createStoryAPI({ login: unavailable }) },
};
export const Google: Story = {
  args: { api: createStoryAPI().google, title: "Google（@g.kogakuin.jp）" },
};
export const GoogleUnauthenticated: Story = {
  args: {
    api: { ...createStoryAPI().google, auth: async () => ({ status: "unauthenticated" }) },
    title: "Google（@g.kogakuin.jp）",
  },
};
