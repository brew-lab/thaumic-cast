import { useState, useEffect } from 'preact/hooks';
import { useTranslation } from 'react-i18next';
import { createLogger } from '@thaumic-cast/shared';
import type { SupportedCodecsResult } from '@thaumic-cast/protocol';
import { loadCodecSupport } from '../../lib/codec-cache';

const log = createLogger('CodecSupport');

/**
 * Default empty codec support result.
 */
const EMPTY_SUPPORT: SupportedCodecsResult = {
  supported: [],
  sampleRateSupport: [],
  availableCodecs: [],
  defaultCodec: null,
  defaultBitrate: null,
};

/**
 * Hook for detecting and caching supported audio codecs.
 * Uses session storage to cache results for the browser session.
 * @returns Codec support info and loading state
 */
export function useCodecSupport(): {
  codecSupport: SupportedCodecsResult;
  loading: boolean;
  error: string | null;
} {
  const { t } = useTranslation();
  const [codecSupport, setCodecSupport] = useState<SupportedCodecsResult>(EMPTY_SUPPORT);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    loadCodecSupport()
      .then(setCodecSupport)
      .catch((err) => {
        log.error('Codec detection failed:', err);
        setError(t('error_codec_detection'));
      })
      .finally(() => setLoading(false));
  }, []);

  return { codecSupport, loading, error };
}
