import PostalMime from "postal-mime";
import { guid } from "./remarks.js";

const address = (a) => [a?.name, a?.address].filter(Boolean).join(" ");
const recipients = (list) => (list ?? []).map(address).filter(Boolean).join(", ");

// Only plain text goes into the project. Never display raw HTML or fetch remote content.
async function message(file) {
  if (file.size > 32 * 1024 * 1024) throw new Error("Email exceeds 32 MB");
  const bytes = await file.arrayBuffer();
  const mail = await PostalMime.parse(bytes);
  if (!mail.from && !mail.subject) throw new Error("Missing email headers");
  const key = mail.messageId || Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)), (b) => b.toString(16).padStart(2, "0")).join("");
  const names = mail.attachments.map((a) => a.filename).filter(Boolean);
  const text = [
    mail.to?.length && "To · " + recipients(mail.to),
    mail.cc?.length && "Cc · " + recipients(mail.cc),
    names.length && "Attachment names · " + names.join(", "),
    mail.text?.trim(),
  ].filter(Boolean).join("\n\n");
  return {
    key, parents: [mail.inReplyTo, ...(mail.references ?? "").split(/\s+/).reverse()].filter(Boolean),
    title: mail.subject || file.name, author: address(mail.from), date: mail.date || "",
    text: text || "(No text body)",
  };
}

export async function importMail(issues, files, buyer) {
  const next = issues.slice();
  const known = new Map();
  next.forEach((issue, index) => {
    if (issue.source?.kind === "email") known.set(issue.source.messageId, index);
    for (const comment of issue.comments) if (comment.messageId) known.set(comment.messageId, index);
  });
  const messages = [], errors = [];
  let duplicates = 0, added = 0;
  for (const file of files) {
    try { messages.push(await message(file)); }
    catch (e) { errors.push(file.name + " · " + e.message); }
  }
  for (const { key, parents, title, author, date, text } of messages.sort((a, b) => a.date.localeCompare(b.date))) {
    if (known.has(key)) { duplicates++; continue; }
    const parent = parents.map((id) => known.get(id)).find((k) => k !== undefined);
    const topic = next[parent];
    if (topic && (!buyer.plot || buyer.plot === topic.buyer?.plot) && (!buyer.option || buyer.option === topic.buyer?.option)) {
      known.set(key, parent);
      const comment = { guid: guid(), author, date, comment: text, messageId: key };
      next[parent] = { ...topic, comments: [...topic.comments, comment] };
    } else {
      known.set(key, next.length);
      next.push({ guid: guid(), type: "Email", title, author, date, description: text, comments: [],
        source: { kind: "email", messageId: key }, buyer });
    }
    added++;
  }
  return { next, errors, duplicates, added };
}
