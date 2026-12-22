import { invoke } from "@tauri-apps/api/core";
import { ChevronRight, ExternalLink } from "lucide-react";
import type { Language } from "../i18n";

export type GuideTopic = "canvas" | "google" | "outlook" | "outlookLink" | "apple" | "quota";

interface Guide {
  summary: string;
  steps: string[];
  note?: string;
  link?: { label: string; url: string };
}

const GUIDES: Record<GuideTopic, Record<Language, Guide>> = {
  canvas: {
    vi: {
      summary: "Cách lấy link Canvas",
      steps: [
        "Mở Canvas, chọn Calendar ở thanh bên trái.",
        "Bấm Calendar Feed ở cuối cột bên phải.",
        "Sao chép link, dán vào ô ở trên rồi bấm Lưu.",
      ],
      note: "Ai có link này đều xem được lịch của bạn. Đừng gửi cho người khác.",
    },
    en: {
      summary: "How to get the Canvas link",
      steps: [
        "Open Canvas and choose Calendar in the left bar.",
        "Click Calendar Feed at the bottom of the right column.",
        "Copy the link, paste it above and press Save.",
      ],
      note: "Anyone with this link can read your calendar. Do not share it.",
    },
  },
  google: {
    vi: {
      summary: "Cách nối Google Calendar",
      steps: [
        "Mở Google Cloud Console, tạo một project.",
        "Vào APIs & Services, Library, bật Google Calendar API.",
        "Vào Google Auth Platform, chọn External, điền tên app và email.",
        "Ở mục Audience bấm Publish app. Để ở Testing thì cứ 7 ngày phải đăng nhập lại.",
        "Vào Clients, Create client, chọn Desktop app.",
        "Dán Client ID và Client secret vào hai ô ở trên, bấm Lưu khóa rồi Kết nối.",
        "Google báo app chưa xác minh thì bấm Advanced rồi đi tiếp (đây là app của chính bạn).",
      ],
      note: "Khóa chỉ lưu trong Windows Credential Manager. Đừng dán khóa vào chat hay đưa lên git.",
      link: { label: "Mở Google Cloud Console", url: "https://console.cloud.google.com/" },
    },
    en: {
      summary: "How to connect Google Calendar",
      steps: [
        "Open Google Cloud Console and create a project.",
        "Go to APIs & Services, Library, and enable Google Calendar API.",
        "Go to Google Auth Platform, choose External, fill in the app name and email.",
        "Under Audience press Publish app. In Testing you must sign in again every 7 days.",
        "Go to Clients, Create client, choose Desktop app.",
        "Paste the Client ID and Client secret above, press Save keys, then Connect.",
        "If Google says the app is unverified, press Advanced and continue (it is your own app).",
      ],
      note: "Keys stay in Windows Credential Manager. Never paste them into a chat or commit them.",
      link: { label: "Open Google Cloud Console", url: "https://console.cloud.google.com/" },
    },
  },
  outlook: {
    vi: {
      summary: "Cách nối Outlook (xem và sửa)",
      steps: [
        "Mở Microsoft Entra, vào App registrations, bấm New registration.",
        "Ở Supported account types chọn loại có cả tài khoản Microsoft cá nhân.",
        "Vào Authentication, Add a platform, chọn Mobile and desktop applications, thêm http://localhost.",
        "Vào API permissions, thêm Microsoft Graph, Delegated, Calendars.ReadWrite.",
        "Sao chép Application (client) ID, dán vào ô ở trên, bấm Lưu khóa rồi Kết nối.",
      ],
      note: "Tài khoản trường có thể không cho đăng ký app. Khi đó dùng link lịch Outlook bên dưới (chỉ xem).",
      link: { label: "Mở Microsoft Entra", url: "https://entra.microsoft.com/" },
    },
    en: {
      summary: "How to connect Outlook (view and edit)",
      steps: [
        "Open Microsoft Entra, go to App registrations, press New registration.",
        "Under Supported account types pick the option that includes personal Microsoft accounts.",
        "Go to Authentication, Add a platform, Mobile and desktop applications, add http://localhost.",
        "Go to API permissions, add Microsoft Graph, Delegated, Calendars.ReadWrite.",
        "Copy the Application (client) ID, paste it above, press Save keys, then Connect.",
      ],
      note: "A school account may not allow app registration. Use the Outlook calendar link below instead (read only).",
      link: { label: "Open Microsoft Entra", url: "https://entra.microsoft.com/" },
    },
  },
  outlookLink: {
    vi: {
      summary: "Cách lấy link lịch Outlook",
      steps: [
        "Mở Outlook trên web, bấm biểu tượng bánh răng.",
        "Vào Calendar, Shared calendars.",
        "Ở Publish a calendar chọn lịch, chọn Can view all details, bấm Publish.",
        "Sao chép link ICS, dán vào ô ở trên rồi bấm Lưu.",
      ],
      note: "Ai có link này đều xem được lịch. Trường có thể tắt chức năng publish.",
      link: { label: "Mở Outlook trên web", url: "https://outlook.office.com/calendar/" },
    },
    en: {
      summary: "How to get the Outlook calendar link",
      steps: [
        "Open Outlook on the web and press the gear icon.",
        "Go to Calendar, Shared calendars.",
        "Under Publish a calendar pick a calendar, choose Can view all details, press Publish.",
        "Copy the ICS link, paste it above and press Save.",
      ],
      note: "Anyone with this link can read the calendar. A school may disable publishing.",
      link: { label: "Open Outlook on the web", url: "https://outlook.office.com/calendar/" },
    },
  },
  apple: {
    vi: {
      summary: "Cách lấy link lịch Apple",
      steps: [
        "Trên iPhone mở app Lịch, bấm Lịch ở cuối màn hình.",
        "Bấm chữ i cạnh một lịch iCloud.",
        "Bật Lịch công khai, bấm Chia sẻ liên kết và sao chép.",
        "Gửi link sang máy tính, dán vào ô ở trên rồi bấm Lưu.",
      ],
      note: "Link công khai nghĩa là ai có link đều xem được. Ciel chỉ đọc, không sửa lịch Apple.",
    },
    en: {
      summary: "How to get the Apple calendar link",
      steps: [
        "On iPhone open Calendar and tap Calendars at the bottom.",
        "Tap the i next to an iCloud calendar.",
        "Turn on Public Calendar, tap Share Link and copy it.",
        "Send the link to this computer, paste it above and press Save.",
      ],
      note: "A public link means anyone holding it can read it. Ciel never edits Apple calendars.",
    },
  },
  quota: {
    vi: {
      summary: "Cách nối Claude, Codex, Antigravity",
      steps: [
        "Claude: mở terminal, gõ claude, rồi /login và chọn tài khoản Claude (gói Pro hoặc Max), không chọn API key.",
        "Codex: cài Codex và đăng nhập bằng tài khoản ChatGPT.",
        "Antigravity: cài CLI agy và đăng nhập.",
        "Quay lại màn chính, bấm nút cập nhật quota.",
      ],
      note: "Ciel chỉ hỏi số quota qua chính các công cụ đó, không đọc mật khẩu, token hay API key.",
    },
    en: {
      summary: "How to connect Claude, Codex, Antigravity",
      steps: [
        "Claude: in a terminal run claude, then /login and pick your Claude account (Pro or Max), not an API key.",
        "Codex: install Codex and sign in with your ChatGPT account.",
        "Antigravity: install the agy CLI and sign in.",
        "Back on the main screen, press the refresh quota button.",
      ],
      note: "Ciel only asks those tools for quota numbers. It reads no password, token or API key.",
    },
  },
};

export function ConnectGuide({ topic, language }: { topic: GuideTopic; language: Language }) {
  const guide = GUIDES[topic][language];
  return (
    <details className="guide">
      <summary>
        <ChevronRight size={13} strokeWidth={2} aria-hidden="true" />
        {guide.summary}
      </summary>
      <ol>
        {guide.steps.map((step) => (
          <li key={step}>{step}</li>
        ))}
      </ol>
      {guide.link && (
        <button
          type="button"
          className="btn-flat"
          onClick={() => void invoke("open_https_url", { url: guide.link!.url })}
        >
          {guide.link.label}
          <ExternalLink size={12} strokeWidth={1.85} style={{ marginLeft: 6, verticalAlign: -2 }} />
        </button>
      )}
      {guide.note && <p className="field-msg">{guide.note}</p>}
    </details>
  );
}
