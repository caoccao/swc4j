/*
 * Copyright (c) 2023-2025. caoccao.com Sam Cao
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

package com.caoccao.swc4j.sanitizer.checkers;

import com.caoccao.swc4j.Swc4j;
import com.caoccao.swc4j.ast.enums.Swc4jAstType;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstProgram;
import com.caoccao.swc4j.exceptions.Swc4jCoreException;
import com.caoccao.swc4j.options.Swc4jParseOptions;
import com.caoccao.swc4j.outputs.Swc4jParseOutput;
import com.caoccao.swc4j.sanitizer.exceptions.SanitizerException;
import com.caoccao.swc4j.sanitizer.options.SanitizerOptions;
import com.caoccao.swc4j.sanitizer.visitors.ISanitizerVisitor;
import com.caoccao.swc4j.utils.AssertionUtils;
import com.caoccao.swc4j.utils.StringUtils;

/**
 * The type Base sanitizer checker.
 *
 * @since 0.7.0
 */
@SuppressWarnings("unchecked")
public abstract class BaseSanitizerChecker implements ISanitizerChecker {
    /**
     * The constant swc4j.
     *
     * @since 0.7.0
     */
    protected static final Swc4j swc4j = new Swc4j();
    /**
     * The Code string.
     *
     * @since 0.7.0
     */
    protected String codeString;
    /**
     * The Option.
     *
     * @since 0.7.0
     */
    protected SanitizerOptions options;
    /**
     * The Root parser.
     *
     * @since 0.7.0
     */
    protected ISwc4jAstProgram<? extends ISwc4jAst> program;

    /**
     * Instantiates a new Base sanitizer checker.
     *
     * @since 0.7.0
     */
    public BaseSanitizerChecker() {
        this(SanitizerOptions.Default);
    }

    /**
     * Instantiates a new Base sanitizer checker.
     *
     * @param options the option
     * @since 0.7.0
     */
    public BaseSanitizerChecker(SanitizerOptions options) {
        codeString = null;
        program = null;
        setOptions(options);
    }

    @Override
    public void check(String codeString) throws SanitizerException {
        reset();
        this.codeString = codeString;
        validateBlank();
        Swc4jParseOptions parseOptions = new Swc4jParseOptions()
                .setMediaType(options.getMediaType())
                .setParseMode(options.getParseMode())
                .setSpecifier(options.getSpecifier())
                .setCaptureAst(true);
        try {
            Swc4jParseOutput output = swc4j.parse(codeString, parseOptions);
            program = output.getProgram();
            ISanitizerVisitor visitor = options.getVisitor();
            if (visitor != null) {
                try {
                    program.visit(visitor);
                } catch (Throwable t) {
                    if (visitor.getException() != null) {
                        // The spans refer to the source text, which has no byte order mark.
                        throw visitor.getException().setCodeString(output.getSourceText());
                    } else {
                        throw SanitizerException.unknownError(t.getMessage(), t);
                    }
                }
            }
        } catch (Swc4jCoreException e) {
            throw SanitizerException.parsingError(e);
        }
    }

    /**
     * Gets code string.
     *
     * @return the code string
     * @since 0.7.0
     */
    public String getCodeString() {
        return codeString;
    }

    /**
     * Gets name.
     *
     * @return the name
     * @since 0.7.0
     */
    public abstract String getName();

    @Override
    public SanitizerOptions getOptions() {
        return options;
    }

    @Override
    @SuppressWarnings("unchecked")
    public <AST extends ISwc4jAst> ISwc4jAstProgram<AST> getProgram() {
        return (ISwc4jAstProgram<AST>) program;
    }

    /**
     * Reset.
     *
     * @since 0.7.0
     */
    protected void reset() {
        codeString = null;
        program = null;
    }

    @Override
    public void setOptions(SanitizerOptions options) {
        this.options = AssertionUtils.notNull(options, "Options");
    }

    /**
     * Validate blank.
     *
     * @throws SanitizerException the sanitizer exception
     * @since 0.7.0
     */
    protected void validateBlank() throws SanitizerException {
        if (StringUtils.isBlank(codeString)) {
            throw SanitizerException.emptyCodeString().setCodeString(codeString);
        }
    }

    /**
     * Validate body not empty.
     *
     * @throws SanitizerException the sanitizer exception
     * @since 0.7.0
     */
    protected void validateBodyNotEmpty() throws SanitizerException {
        if (program.getBody().isEmpty()) {
            throw SanitizerException.nodeCountTooSmall(1, program.getBody().size())
                    .setCodeString(codeString).setNode(program);
        }
    }

    /**
     * Validate body size.
     *
     * @param maxSize the max size
     * @throws SanitizerException the sanitizer exception
     * @since 0.7.0
     */
    protected void validateBodySize(int maxSize) throws SanitizerException {
        if (program.getBody().size() > maxSize) {
            throw SanitizerException.nodeCountTooLarge(maxSize, program.getBody().size())
                    .setCodeString(codeString).setNode(program);
        }
    }

    /**
     * Validate node.
     *
     * @param <T>          the type parameter
     * @param node         the node
     * @param expectedType the expected type
     * @return the node
     * @throws SanitizerException the sanitizer exception
     * @since 0.7.0
     */
    protected <T extends ISwc4jAst> T validateNode(ISwc4jAst node, Swc4jAstType expectedType) throws SanitizerException {
        if (node.getType() != expectedType) {
            throw SanitizerException.invalidNode(
                            getName(),
                            Swc4jAstType.getName(expectedType.getAstClass()),
                            Swc4jAstType.getName(node.getType().getAstClass()))
                    .setCodeString(codeString).setNode(node);
        }
        return (T) node.as(expectedType.getAstClass());
    }

    /**
     * Validate node.
     *
     * @param <T>           the type parameter
     * @param node          the node
     * @param expectedClass the expected class
     * @return the node
     * @throws SanitizerException the sanitizer exception
     * @since 0.7.0
     */
    protected <T extends ISwc4jAst> T validateNode(ISwc4jAst node, Class<? extends ISwc4jAst> expectedClass) throws SanitizerException {
        if (!expectedClass.isAssignableFrom(node.getClass())) {
            throw SanitizerException.invalidNode(
                            getName(),
                            Swc4jAstType.getName(expectedClass),
                            Swc4jAstType.getName(node.getType().getAstClass()))
                    .setCodeString(codeString).setNode(node);
        }
        return (T) node.as(expectedClass);
    }

    /**
     * Validate shebang.
     *
     * @param expectedClass the expected class
     * @throws SanitizerException the sanitizer exception
     * @since 0.7.0
     */
    protected void validateShebang(Class<? extends ISwc4jAst> expectedClass) throws SanitizerException {
        if (!options.isShebangEnabled() && program.getShebang().isPresent()) {
            throw SanitizerException.invalidNode(
                            getName(),
                            Swc4jAstType.getName(expectedClass),
                            "Shebang " + program.getShebang().get())
                    .setCodeString(codeString).setNode(program);
        }
    }
}
