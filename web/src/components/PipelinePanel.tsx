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

/** Live view of the BIU/EU pipeline and six-byte 8086 prefetch FIFO. */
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
        <p className="panel-body muted small">Assemble a program to inspect the BIU/EU pipeline and prefetch queue.</p>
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
        <p className="group-label">Execution Unit (EU)</p>
        <dl className="pipeline-metrics">
          <div className="pipeline-fact">
            <dt>CS:IP</dt>
            <dd className="mono">{hex(cs)}:{hex(ip)}</dd>
          </div>
          <div className="pipeline-fact">
            <dt>Instr Addr</dt>
            <dd className="mono">
              {pipeline.instructionAddress !== null ? `${hex(pipeline.instructionAddress)}h` : '—'}
            </dd>
          </div>
          <div className="pipeline-fact">
            <dt>Instruction</dt>
            <dd className="mono" data-testid="pipeline-instruction">{pipeline.instruction ?? '—'}</dd>
          </div>
          <div className="pipeline-fact">
            <dt>Bytes</dt>
            <dd className="mono" data-testid="pipeline-bytes">
              {pipeline.bytes.length ? pipeline.bytes.map(hexByte).join(' ') : '—'}
            </dd>
          </div>
        </dl>

        <p className="group-label">Six-byte prefetch queue</p>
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

        <p className="group-label">Bus Interface Unit (BIU)</p>
        <dl className="pipeline-metrics">
          <div className="pipeline-fact">
            <dt>Next Fetch</dt>
            <dd className="mono">{hex(queue.fetchSegment)}:{hex(queue.nextFetchOffset)}</dd>
          </div>
          <div className="pipeline-fact">
            <dt>Fetches</dt>
            <dd className="mono" data-testid="pipeline-fetch-count">{queue.fetchCount}</dd>
          </div>
          <div className="pipeline-fact">
            <dt>Fetched</dt>
            <dd className="mono" data-testid="pipeline-fetched-bytes">{queue.fetchedBytes} B</dd>
          </div>
          <div className="pipeline-fact">
            <dt>Consumed</dt>
            <dd className="mono" data-testid="pipeline-consumed-bytes">{queue.consumedBytes} B</dd>
          </div>
          <div className="pipeline-fact">
            <dt>Flushes</dt>
            <dd className="mono" data-testid="pipeline-flush-count">{queue.flushCount}</dd>
          </div>
          <div className="pipeline-fact">
            <dt>Empty Waits</dt>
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
