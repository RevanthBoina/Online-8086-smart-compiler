import type { PipelineEvent, PipelineState } from '../engine';
import { hex, hexAddress, hexByte } from '../format';

function eventLabel(type: PipelineEvent['type']): string {
  switch (type) {
    case 'fetch': return 'BIU FETCH';
    case 'consume': return 'EU CONSUME';
    case 'flush': return 'QUEUE FLUSH';
  }
}

function eventDetail(event: PipelineEvent): string {
  switch (event.type) {
    case 'fetch':
      return `${hex(event.cs)}:${hex(event.offset)} ← ${event.bytes.map(hexByte).join(' ')}`;
    case 'consume':
      return `${hex(event.cs)}:${hex(event.ip)} (${hexAddress(event.physicalAddress)}h) → ${hexByte(event.byte)}`;
    case 'flush':
      return `${hex(event.cs)}:${hex(event.target)} (${event.discarded} discarded)`;
  }
}

type Props = {
  pipeline: PipelineState | null;
  cs: number;
  ip: number;
  status: string;
};

/** Live view of the Bus Interface Unit (BIU), Execution Unit (EU), and six-byte 8086 prefetch queue. */
export function PipelinePanel({ pipeline, cs, ip, status }: Props) {
  if (!pipeline) {
    return (
      <section className="panel pipeline-panel" aria-label="Pipeline inspector">
        <div className="panel-heading">
          <div className="panel-title">
            <strong>Pipeline</strong>
            <span className="tag">{status}</span>
          </div>
        </div>
        <p className="panel-body muted small">
          Assemble a program to inspect the Bus Interface Unit (BIU), Execution Unit (EU), and six-byte prefetch queue.
        </p>
      </section>
    );
  }

  const { queue } = pipeline;
  const slots = Array.from({ length: queue.capacity }, (_, index) => queue.entries[index] ?? null);

  return (
    <section className="panel pipeline-panel" aria-label="Pipeline inspector" data-testid="pipeline-panel">
      <div className="panel-heading">
        <div className="panel-title">
          <strong>Pipeline</strong>
          <span className="tag" data-testid="pipeline-stage">{pipeline.stage}</span>
        </div>
        <span className="panel-meta mono" data-testid="pipeline-occupancy">
          {queue.length}/{queue.capacity} B
        </span>
      </div>

      <div className="panel-body pipeline-body">
        <p className="group-label">Execution Unit (EU) State</p>
        <dl className="pipeline-metrics">
          <div className="pipeline-fact">
            <dt title="Current execution position using Code Segment (CS) and Instruction Pointer (IP)">
              Current Position (CS:IP)
            </dt>
            <dd className="mono">{hex(cs)}:{hex(ip)}</dd>
          </div>
          <div className="pipeline-fact">
            <dt title="Offset of the most recently executed instruction">
              Last Instruction Address
            </dt>
            <dd className="mono">
              {pipeline.instructionAddress !== null ? `${hex(pipeline.instructionAddress)}h` : '—'}
            </dd>
          </div>
        </dl>

        <p className="group-label">Instruction Information</p>
        <dl className="pipeline-metrics">
          <div className="pipeline-fact">
            <dt>Instruction</dt>
            <dd className="mono" data-testid="pipeline-instruction">{pipeline.instruction ?? '—'}</dd>
          </div>
          <div className="pipeline-fact">
            <dt>Instruction Bytes</dt>
            <dd className="mono" data-testid="pipeline-bytes">
              {pipeline.bytes.length ? pipeline.bytes.map(hexByte).join(' ') : '—'}
            </dd>
          </div>
        </dl>

        <p className="group-label">Six-Byte Prefetch Queue</p>
        <div className="queue-grid" role="list" aria-label="Prefetch queue slots" data-testid="prefetch-queue">
          {slots.map((entry, index) => (
            <div
              key={index}
              role="listitem"
              className={`queue-slot ${entry ? 'filled' : 'empty'}`}
              data-testid={`queue-slot-${index}`}
            >
              <span className="queue-index">Q{index}</span>
              <strong className="mono queue-byte">{entry ? hexByte(entry.byte) : '—'}</strong>
              <span className="mono queue-addr">
                {entry ? `${hex(entry.ip)}` : 'empty'}
              </span>
              {entry ? (
                <span className="mono queue-phys" title="Physical address">
                  {hexAddress(entry.physicalAddress)}h
                </span>
              ) : null}
            </div>
          ))}
        </div>

        <p className="group-label">Bus Interface Unit (BIU) State</p>
        <dl className="pipeline-metrics">
          <div className="pipeline-fact">
            <dt title="Address of the next BIU prefetch read">
              Next Prefetch Address
            </dt>
            <dd className="mono">{hex(queue.fetchSegment)}:{hex(queue.nextFetchOffset)}</dd>
          </div>
          <div className="pipeline-fact">
            <dt>Fetch Operations</dt>
            <dd className="mono" data-testid="pipeline-fetch-count">{queue.fetchCount}</dd>
          </div>
          <div className="pipeline-fact">
            <dt>Bytes Fetched</dt>
            <dd className="mono" data-testid="pipeline-fetched-bytes">{queue.fetchedBytes} B</dd>
          </div>
          <div className="pipeline-fact">
            <dt>Bytes Consumed</dt>
            <dd className="mono" data-testid="pipeline-consumed-bytes">{queue.consumedBytes} B</dd>
          </div>
          <div className="pipeline-fact">
            <dt>Queue Flushes</dt>
            <dd className="mono" data-testid="pipeline-flush-count">{queue.flushCount}</dd>
          </div>
          <div className="pipeline-fact">
            <dt>Empty-Queue Waits</dt>
            <dd className="mono" data-testid="pipeline-empty-waits">{queue.emptyWaitCount}</dd>
          </div>
        </dl>

        <p className="group-label">Recent Pipeline Activity</p>
        {queue.events.length === 0 ? (
          <p className="muted small pipeline-events-empty" data-testid="pipeline-events-empty">
            No pipeline events yet.
          </p>
        ) : (
          <ol className="pipeline-events" aria-label="Recent pipeline activity" data-testid="pipeline-events">
            {queue.events.map((event, index) => (
              <li
                key={index}
                className={`pipeline-event pipeline-event-${event.type}`}
                data-testid="pipeline-event"
                data-event-type={event.type}
              >
                <span className="pipeline-event-label">{eventLabel(event.type)}</span>
                <span className="mono pipeline-event-detail">{eventDetail(event)}</span>
              </li>
            ))}
          </ol>
        )}
      </div>
    </section>
  );
}
