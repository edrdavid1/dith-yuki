import { useCallback, useRef, useEffect } from 'react';
import { createPortal } from 'react-dom';
import styles from '../features/document/NewProjectDialog.module.css';
import { bind } from '../shared/ui/cn';
import { DialogTitlebar } from '../shared/ui/WindowTitlebar';

const cn = bind(styles);

export type FormatMigrateSaveChoice = 'saveAs' | 'overwrite' | 'cancel';

export interface FormatMigrateSaveDialogProps {
  isOpen: boolean;
  basename?: string;
  onChoice: (choice: FormatMigrateSaveChoice) => void;
}

/**
 * Phase 2: after opening a migrated (older-format) project, Save asks before
 * overwriting. Default focus is «Save as new file».
 */
export default function FormatMigrateSaveDialog({
  isOpen,
  basename = 'project.dyproj',
  onChoice,
}: FormatMigrateSaveDialogProps) {
  const primaryRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (isOpen) primaryRef.current?.focus();
  }, [isOpen]);

  const handleOverlayClick = useCallback(
    (e: React.MouseEvent) => {
      if (e.target === e.currentTarget) onChoice('cancel');
    },
    [onChoice]
  );

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        onChoice('cancel');
      }
    },
    [onChoice]
  );

  if (!isOpen) return null;

  return createPortal(
    <div
      className={cn('new-project-overlay')}
      onClick={handleOverlayClick}
      data-testid="format-migrate-save-overlay"
    >
      <div
        className={cn('new-project-dialog')}
        role="dialog"
        aria-modal="true"
        aria-labelledby="format-migrate-save-title"
        onKeyDown={handleKeyDown}
      >
        <DialogTitlebar
          title="Older format"
          titleId="format-migrate-save-title"
          onClose={() => onChoice('cancel')}
        />
        <div className={cn('new-project-body')}>
          <p className={cn('new-project-field')}>
            «{basename}» was created in an older format. Saving will update it to the current
            format. Older versions of Dither may not open the result.
          </p>
          <div className={cn('new-project-footer')}>
            <button
              type="button"
              className={cn('new-project-btn')}
              onClick={() => onChoice('cancel')}
            >
              Cancel
            </button>
            <button
              type="button"
              className={cn('new-project-btn')}
              onClick={() => onChoice('overwrite')}
            >
              Overwrite original
            </button>
            <button
              ref={primaryRef}
              type="button"
              className={cn('new-project-btn', 'new-project-btn-primary')}
              onClick={() => onChoice('saveAs')}
              data-testid="format-migrate-save-as"
            >
              Save as new file
            </button>
          </div>
        </div>
      </div>
    </div>,
    document.body
  );
}
