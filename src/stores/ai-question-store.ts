import { create } from "zustand";
import { tauriCommands } from "@/lib/tauri";
import type { AiQuestionTurn } from "@/types/ai";

export interface AiQuestion extends AiQuestionTurn {
  id: string;
  createdAt: number;
}

interface QuestionState {
  roomId: number | null;
  draft: string;
  questions: AiQuestion[];
  error: string | null;
  reset: (roomId: number | null) => void;
  setDraft: (text: string) => void;
  ask: (roomId: number, text: string) => Promise<void>;
}

// 只在弹幕窗口内存中保留本房间的问答，标签页和输入栏卸载时也能接收回复。
export const useAiQuestionStore = create<QuestionState>((set, get) => ({
  roomId: null,
  draft: "",
  questions: [],
  error: null,
  reset: (roomId) => set({ roomId, draft: "", questions: [], error: null }),
  setDraft: (draft) => set({ draft, error: null }),
  ask: async (roomId, text) => {
    const { questions, roomId: currentRoom } = get();
    const question = text.trim();
    if (roomId !== currentRoom || !question || questions[0]?.answer === "") return;

    const pending: AiQuestion = {
      id: crypto.randomUUID(),
      createdAt: Date.now() / 1000,
      question,
      answer: "",
    };
    const history = questions.slice(0, 4).reverse().map(({ question, answer }) => ({ question, answer }));
    set({ draft: "", questions: [pending, ...questions].slice(0, 50), error: null });
    try {
      const answer = await tauriCommands.ai.ask(roomId, question, history);
      if (!answer?.trim()) throw new Error("AI_EMPTY_REPLY");
      // 切房、重新开播或清空后，旧请求不能重新插入对话。
      if (get().questions[0] !== pending) return;
      set({ questions: [{ ...pending, answer }, ...questions].slice(0, 50) });
    } catch (reason) {
      if (get().questions[0] !== pending) return;
      set({ questions, draft: text, error: reason instanceof Error ? reason.message : String(reason) });
    }
  },
}));
