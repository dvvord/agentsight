// SPDX-License-Identifier: MIT
// Copyright (c) 2026 eunomia-bpf org.

'use client';

import { useState, useMemo } from 'react';
import { Event } from '@/types/event';

interface PromptViewProps {
  events: Event[];
}

interface Message {
  role: string;
  content: string | object;
}

export function PromptView({ events }: PromptViewProps) {
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [searchTerm, setSearchTerm] = useState('');

  const promptEvents = useMemo(() => {
    return events
      .filter(e => e.source === 'prompt')
      .filter(e => {
        if (!searchTerm) return true;
        const term = searchTerm.toLowerCase();
        const model = (e.data?.model || '').toLowerCase();
        const msgs = JSON.stringify(e.data?.messages || '').toLowerCase();
        return model.includes(term) || msgs.includes(term);
      });
  }, [events, searchTerm]);

  const formatTime = (timestamp: number) => {
    const d = new Date(timestamp);
    return d.toLocaleTimeString('en-US', { hour12: false, hour: '2-digit', minute: '2-digit', second: '2-digit' })
      + '.' + d.getMilliseconds().toString().padStart(3, '0');
  };

  const getRoleBadgeColor = (role: string) => {
    switch (role) {
      case 'system': return 'bg-purple-100 text-purple-700';
      case 'user': return 'bg-blue-100 text-blue-700';
      case 'assistant': return 'bg-green-100 text-green-700';
      case 'tool': return 'bg-orange-100 text-orange-700';
      default: return 'bg-gray-100 text-gray-700';
    }
  };

  const getContentText = (content: string | object): string => {
    if (typeof content === 'string') return content;
    if (Array.isArray(content)) {
      return content
        .map(c => {
          if (typeof c === 'string') return c;
          if (c.type === 'text') return c.text || '';
          if (c.type === 'tool_result') return `[Tool Result: ${c.tool_use_id}]`;
          if (c.type === 'tool_use') return `[Tool: ${c.name}]`;
          return JSON.stringify(c);
        })
        .join('\n');
    }
    return JSON.stringify(content, null, 2);
  };

  const getPromptSummary = (data: Record<string, unknown>) => {
    const messages = data?.messages as Message[] | undefined;
    if (!messages || !Array.isArray(messages)) return 'No messages';
    const userMsgs = messages.filter(m => m.role === 'user');
    if (userMsgs.length === 0) return `${messages.length} messages`;
    const lastUser = userMsgs[userMsgs.length - 1];
    const text = getContentText(lastUser.content);
    return text.length > 100 ? text.slice(0, 100) + '...' : text;
  };

  return (
    <div className="bg-white rounded-lg shadow-md">
      <div className="border-b border-gray-200 p-4">
        <div className="flex items-center justify-between">
          <h2 className="text-lg font-semibold text-gray-900">
            Prompts
            <span className="ml-2 text-sm font-normal text-gray-500">
              ({promptEvents.length} requests)
            </span>
          </h2>
          <input
            type="text"
            placeholder="Search prompts..."
            value={searchTerm}
            onChange={(e) => setSearchTerm(e.target.value)}
            className="px-3 py-1.5 text-sm border border-gray-300 rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500"
          />
        </div>
      </div>

      <div className="max-h-[600px] overflow-y-auto">
        {promptEvents.length === 0 ? (
          <div className="p-8 text-center text-gray-500">
            {events.some(e => e.source === 'http_parser')
              ? 'No LLM prompts detected. Prompts are extracted from POST requests to known LLM API endpoints (/v1/messages, /v1/chat/completions, etc.).'
              : 'No events loaded. Sync data or upload a log file to see prompts.'}
          </div>
        ) : (
          <div className="divide-y divide-gray-100">
            {promptEvents.map((event, idx) => {
              const id = event.id || `prompt-${idx}`;
              const isExpanded = expandedId === id;
              const model = event.data?.model || 'unknown';
              const endpoint = event.data?.endpoint || '';
              const messages = (event.data?.messages || []) as Message[];
              const tools = event.data?.tools as unknown[] | undefined;
              const system = event.data?.system;
              const summary = getPromptSummary(event.data);

              return (
                <div
                  key={id}
                  className="hover:bg-gray-50 cursor-pointer transition-colors"
                  onClick={() => setExpandedId(isExpanded ? null : id)}
                >
                  <div className="px-4 py-3">
                    <div className="flex items-center gap-3 mb-1">
                      <span className="text-xs font-mono text-gray-400 w-24 flex-shrink-0">
                        {formatTime(event.timestamp)}
                      </span>
                      <span className="text-xs px-2 py-0.5 rounded-full font-medium bg-indigo-100 text-indigo-700">
                        {model}
                      </span>
                      <span className="text-xs text-gray-400 font-mono">
                        {endpoint}
                      </span>
                      {tools && tools.length > 0 && (
                        <span className="text-xs px-2 py-0.5 rounded-full bg-yellow-100 text-yellow-700">
                          {tools.length} tools
                        </span>
                      )}
                      <span className="text-xs text-gray-400 ml-auto">
                        {messages.length} msgs
                      </span>
                      <svg
                        className={`w-4 h-4 text-gray-400 transition-transform ${isExpanded ? 'rotate-180' : ''}`}
                        fill="none" viewBox="0 0 24 24" stroke="currentColor"
                      >
                        <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M19 9l-7 7-7-7" />
                      </svg>
                    </div>
                    {!isExpanded && (
                      <div className="ml-28 text-sm text-gray-600 truncate">
                        {summary}
                      </div>
                    )}
                  </div>

                  {isExpanded && (
                    <div className="px-4 pb-4 space-y-2">
                      {/* System prompt (Anthropic style) */}
                      {system && (
                        <div className="bg-purple-50 rounded-md p-3">
                          <div className="flex items-center gap-2 mb-1">
                            <span className={`text-xs px-2 py-0.5 rounded-full font-medium ${getRoleBadgeColor('system')}`}>
                              system
                            </span>
                          </div>
                          <pre className="text-xs font-mono text-gray-800 whitespace-pre-wrap break-words max-h-48 overflow-y-auto">
                            {typeof system === 'string' ? system : JSON.stringify(system, null, 2)}
                          </pre>
                        </div>
                      )}

                      {/* Messages */}
                      {messages.map((msg, mIdx) => (
                        <div key={mIdx} className="bg-gray-50 rounded-md p-3">
                          <div className="flex items-center gap-2 mb-1">
                            <span className={`text-xs px-2 py-0.5 rounded-full font-medium ${getRoleBadgeColor(msg.role)}`}>
                              {msg.role}
                            </span>
                          </div>
                          <pre className="text-xs font-mono text-gray-800 whitespace-pre-wrap break-words max-h-48 overflow-y-auto">
                            {getContentText(msg.content)}
                          </pre>
                        </div>
                      ))}

                      {/* Tools */}
                      {tools && tools.length > 0 && (
                        <div className="bg-yellow-50 rounded-md p-3">
                          <div className="text-xs font-medium text-yellow-700 mb-1">
                            Available Tools ({tools.length})
                          </div>
                          <pre className="text-xs font-mono text-gray-800 whitespace-pre-wrap break-words max-h-32 overflow-y-auto">
                            {JSON.stringify(tools, null, 2)}
                          </pre>
                        </div>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
