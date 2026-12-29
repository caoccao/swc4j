/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.memory;

import java.util.ArrayList;
import java.util.List;

/**
 * Information about a loop label (break or continue target).
 */
public class LoopLabelInfo {
    private final String labelName; // null for unlabeled loops
    private final List<PatchInfo> patchPositions = new ArrayList<>();
    private int cleanupDepth;
    /**
     * True if only a break with the name of the label refers to it.
     */
    private boolean namedOnly;

    /**
     * Constructs a LoopLabelInfo.
     *
     * @param labelName the label name (null for unlabeled loops)
     */
    public LoopLabelInfo(String labelName) {
        this.labelName = labelName;
    }

    /**
     * Adds a position that needs to be patched when the target is known.
     *
     * @param offsetPos the offset position
     * @param opcodePos the opcode position
     */
    public void addPatchPosition(int offsetPos, int opcodePos) {
        patchPositions.add(new PatchInfo(offsetPos, opcodePos));
    }

    /**
     * Get the number of the protected regions around the target. A jump to the target leaves all others.
     *
     * @return the number
     */
    public int getCleanupDepth() {
        return cleanupDepth;
    }

    /**
     * Gets the label name.
     *
     * @return the label name (null for unlabeled loops)
     */
    public String getLabelName() {
        return labelName;
    }

    /**
     * Gets the list of positions that need patching.
     *
     * @return the patch positions
     */
    public List<PatchInfo> getPatchPositions() {
        return patchPositions;
    }

    /**
     * Check if a break without a label does not refer to the target.
     *
     * @return true for a labeled statement that is no loop and no switch
     */
    public boolean isNamedOnly() {
        return namedOnly;
    }

    /**
     * Set the number of the protected regions around the target.
     *
     * @param cleanupDepth the number
     */
    public void setCleanupDepth(int cleanupDepth) {
        this.cleanupDepth = cleanupDepth;
    }

    /**
     * Set if a break without a label does not refer to the target.
     *
     * @param namedOnly true for a labeled statement that is no loop and no switch
     */
    public void setNamedOnly(boolean namedOnly) {
        this.namedOnly = namedOnly;
    }
}
