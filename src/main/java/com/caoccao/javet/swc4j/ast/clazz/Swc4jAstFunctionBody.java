/*
 * Copyright (c) 2026. caoccao.com Sam Cao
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

package com.caoccao.javet.swc4j.ast.clazz;

import com.caoccao.javet.swc4j.ast.Swc4jAst;
import com.caoccao.javet.swc4j.ast.enums.Swc4jAstType;
import com.caoccao.javet.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.javet.swc4j.ast.interfaces.ISwc4jAstArrowFunctionBody;
import com.caoccao.javet.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.javet.swc4j.ast.visitors.ISwc4jAstVisitor;
import com.caoccao.javet.swc4j.ast.visitors.Swc4jAstVisitorResponse;
import com.caoccao.javet.swc4j.jni2rust.Jni2RustClass;
import com.caoccao.javet.swc4j.jni2rust.Jni2RustFilePath;
import com.caoccao.javet.swc4j.jni2rust.Jni2RustMethod;
import com.caoccao.javet.swc4j.span.Swc4jSpan;
import com.caoccao.javet.swc4j.utils.AssertionUtils;
import com.caoccao.javet.swc4j.utils.SimpleList;

import java.util.List;

/**
 * The type swc4j ast function body.
 * It is the body of a function, a constructor or an arrow function with a block body.
 */
@Jni2RustClass(filePath = Jni2RustFilePath.AstUtils)
public class Swc4jAstFunctionBody
        extends Swc4jAst
        implements ISwc4jAstArrowFunctionBody {
    /**
     * The Stmts.
     */
    protected final List<ISwc4jAstStmt> stmts;

    /**
     * Instantiates a new swc4j ast function body.
     *
     * @param stmts the stmts
     * @param span  the span
     */
    @Jni2RustMethod
    public Swc4jAstFunctionBody(
            List<ISwc4jAstStmt> stmts,
            Swc4jSpan span) {
        super(span);
        this.stmts = AssertionUtils.notNull(stmts, "Stmts");
        this.stmts.forEach(node -> node.setParent(this));
    }

    /**
     * Create swc4j ast function body.
     *
     * @return the swc4j ast function body
     */
    public static Swc4jAstFunctionBody create() {
        return create(SimpleList.of());
    }

    /**
     * Create swc4j ast function body.
     *
     * @param stmts the stmts
     * @return the swc4j ast function body
     */
    public static Swc4jAstFunctionBody create(List<ISwc4jAstStmt> stmts) {
        return new Swc4jAstFunctionBody(stmts, Swc4jSpan.DUMMY);
    }

    @Override
    public List<ISwc4jAst> getChildNodes() {
        return SimpleList.copyOf(stmts);
    }

    /**
     * Gets stmts.
     *
     * @return the stmts
     */
    @Jni2RustMethod
    public List<ISwc4jAstStmt> getStmts() {
        return stmts;
    }

    @Override
    public Swc4jAstType getType() {
        return Swc4jAstType.FunctionBody;
    }

    @Override
    public boolean replaceNode(ISwc4jAst oldNode, ISwc4jAst newNode) {
        if (!stmts.isEmpty() && newNode instanceof ISwc4jAstStmt newStmt) {
            final int size = stmts.size();
            for (int i = 0; i < size; i++) {
                if (stmts.get(i) == oldNode) {
                    stmts.set(i, newStmt);
                    newNode.setParent(this);
                    return true;
                }
            }
        }
        return false;
    }

    @Override
    public Swc4jAstVisitorResponse visit(ISwc4jAstVisitor visitor) {
        return switch (visitor.visitFunctionBody(this)) {
            case Error -> Swc4jAstVisitorResponse.Error;
            case OkAndBreak -> Swc4jAstVisitorResponse.OkAndContinue;
            default -> super.visit(visitor);
        };
    }
}
