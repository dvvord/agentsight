// SPDX-License-Identifier: MIT
// Copyright (c) 2026 eunomia-bpf org.

'use client';

import { useState, useMemo } from 'react';
import { Event } from '@/types/event';

interface ToolCallViewProps {
  events: Event[];
}

export function ToolCallView({ events }: ToolCallViewProps) {
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [searchTerm, setSearchTerm] = useState('');

  const toolCallEvents = useMemo(() => {
    return events
      .filter(e => e.source === 'tool_call')
      .filter(e => {
        if (!searchTerm) return true;
        const term = searchTerm.toLowerCase();
        const name = (e.data?.tool_name || '').toLowerCase();
        const input = JSON.stringify(e.data?.tool_input || '').toLowerCase();
        return name.includes(term) || input.includes(term);
      });
  }, [events, searchTerm]);

  const formatTime = (timestamp: number) => {
    const d = new Date(timestamp);
    return d.toLocaleTimeString('en-US', { hour12: false, hour: '2-digit', minute: '2-digit', second: '2-digit' })
      + '.' + d.getMilliseconds().toString().padStart(3, '0');
  };

  return (
    <div className="bg-white rounded-lg shadow-md">
      <div className="border-b border-gray-200 p-4">
        <div className="flex items-center justify-between">
          <h2 className="text-lg font-semibold text-gray-900">
            Tool Calls
            <span className="ml-2 text-sm font-normal text-gray-500">
              ({toolCallEvents.length} calls)
            </span>
          </h2>
          <input
            type="text"
            placeholder="Search tool calls..."
            value={searchTerm}
            onChange={(e) => setSearchTerm(e.target.value)}
            className="px-3 py-1.5 text-sm border border-gray-300 rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500"
          />
        </div>
      </div>

      <div className="max-h-[600px] overflow-y-auto">
        {toolCallEvents.length === 0 ? (
          <div className="p-8 text-center text-gray-500">
            {events.some(e => e.source === 'http_parser')
              ? 'No tool calls detected in captured traffic. Tool calls appear when the LLM responds with tool_use or function_call blocks.'
              : 'No events loaded. Sync data or upload a log file to see tool calls.'}
          </div>
        ) : (
          <div className="divide-y divide-gray-100">
            {toolCallEvents.map((event, idx) => {
              const id = event.id || `tc-${idx}`;
              const isExpanded = expandedId === id;
              const format = event.data?.format || 'unknown';
              const toolName = event.data?.tool_name || 'unknown';
              const toolInput = event.data?.tool_input;
              const toolId = event.data?.tool_id;

              const formatBadgeColor = format === 'anthropic'
                ? 'bg-orange-100 text-orange-700'
                : format === 'openai'
                  ? 'bg-green-100 text-green-700'
                  : 'bg-gray-100 text-gray-700';

              return (
                <div
                  key={id}
                  className="hover:bg-gray-50 cursor-pointer transition-colors"
                  onClick={() => setExpandedId(isExpanded ? null : id)}
                >
                  <div className="px-4 py-3 flex items-center gap-3">
                    <span className="text-xs font-mono text-gray-400 w-24 flex-shrink-0">
                      {formatTime(event.timestamp)}
                    </span>
                    <span className={`text-xs px-2 py-0.5 rounded-full font-medium ${formatBadgeColor}`}>
                      {format}
                    </span>
                    <span className="font-medium text-gray-900 font-mono text-sm">
                      {toolName}
                    </span>
                    <span className="text-xs text-gray-400">
                      PID {event.pid} / {event.comm}
                    </span>
                    {toolId && (
                      <span className="text-xs text-gray-400 font-mono ml-auto">
                        {toolId}
                      </span>
                    )}
                    <svg
                      className={`w-4 h-4 text-gray-400 transition-transform ${isExpanded ? 'rotate-180' : ''}`}
                      fill="none" viewBox="0 0 24 24" stroke="currentColor"
                    >
                      <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M19 9l-7 7-7-7" />
                    </svg>
                  </div>

                  {isExpanded && toolInput && (
                    <div className="px-4 pb-3">
                      <div className="bg-gray-50 rounded-md p-3">
                        <div className="text-xs font-medium text-gray-500 mb-1">Input</div>
                        <pre className="text-xs font-mono text-gray-800 whitespace-pre-wrap break-words max-h-64 overflow-y-auto">
                          {typeof toolInput === 'string' ? toolInput : JSON.stringify(toolInput, null, 2)}
                        </pre>
                      </div>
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
