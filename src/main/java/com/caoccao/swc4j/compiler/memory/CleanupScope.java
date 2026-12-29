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

import com.caoccao.swc4j.ast.stmt.Swc4jAstBlockStmt;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;

import java.util.ArrayList;
import java.util.List;

/**
 * A protected region that a return, a break or a continue can leave: a try block or a catch block with a
 * finally block, the statements after a using declaration, or a try block with a catch clause only.
 * <p>
 * The cleanup is emitted at every exit, and the handlers of the region must not cover these copies.
 * The scope remembers the names and the labels at its start, because they are what the cleanup refers to.
 */
public final class CleanupScope {
    private final int breakLabelCount;
    private final int continueLabelCount;
    private final Swc4jAstBlockStmt finallyBlock;
    private final List<Range> gaps = new ArrayList<>();
    private final LocalVariableTable.Scopes localVariableScopes;
    private final Integer resourceSlot;
    private final int typeNarrowingDepth;
    private int gapStartPc = -1;

    /**
     * Instantiates a new cleanup scope.
     *
     * @param finallyBlock        the finally block, or null
     * @param resourceSlot        the slot of the resource to close, or null
     * @param breakLabelCount     the number of the labels for break
     * @param continueLabelCount  the number of the labels for continue
     * @param localVariableScopes the scopes of the local variables
     * @param typeNarrowingDepth  the number of the conditions around the region that give types to variables
     */
    CleanupScope(
            Swc4jAstBlockStmt finallyBlock,
            Integer resourceSlot,
            int breakLabelCount,
            int continueLabelCount,
            LocalVariableTable.Scopes localVariableScopes,
            int typeNarrowingDepth) {
        this.finallyBlock = finallyBlock;
        this.resourceSlot = resourceSlot;
        this.breakLabelCount = breakLabelCount;
        this.continueLabelCount = continueLabelCount;
        this.localVariableScopes = localVariableScopes;
        this.typeNarrowingDepth = typeNarrowingDepth;
    }

    /**
     * End a part of the region that is not protected.
     *
     * @param pc the offset after the part
     */
    public void closeGap(int pc) {
        if (gapStartPc >= 0 && gapStartPc < pc) {
            gaps.add(new Range(gapStartPc, pc));
        }
        gapStartPc = -1;
    }

    int getBreakLabelCount() {
        return breakLabelCount;
    }

    int getContinueLabelCount() {
        return continueLabelCount;
    }

    /**
     * Get the finally block.
     *
     * @return the finally block, or null
     */
    public Swc4jAstBlockStmt getFinallyBlock() {
        return finallyBlock;
    }

    LocalVariableTable.Scopes getLocalVariableScopes() {
        return localVariableScopes;
    }

    /**
     * Get the protected parts of a range of the region.
     *
     * @param startPc the start of the range
     * @param endPc   the end of the range
     * @return the parts without the copies of the cleanup, which may be none
     */
    public List<Range> getProtectedRanges(int startPc, int endPc) {
        List<Range> ranges = new ArrayList<>();
        int pc = startPc;
        for (Range gap : gaps) {
            if (gap.endPc <= pc || gap.startPc >= endPc) {
                continue;
            }
            if (gap.startPc > pc) {
                ranges.add(new Range(pc, gap.startPc));
            }
            pc = gap.endPc;
        }
        if (pc < endPc) {
            ranges.add(new Range(pc, endPc));
        }
        return ranges;
    }

    /**
     * Get the slot of the resource to close.
     *
     * @return the slot, or null
     */
    public Integer getResourceSlot() {
        return resourceSlot;
    }

    int getTypeNarrowingDepth() {
        return typeNarrowingDepth;
    }

    /**
     * Start a part of the region that is not protected.
     *
     * @param pc the offset of the part
     */
    public void openGap(int pc) {
        gapStartPc = pc;
    }

    /**
     * A range of the code.
     *
     * @param startPc the offset of the first instruction
     * @param endPc   the offset after the last instruction
     */
    public record Range(int startPc, int endPc) {
    }
}
